//! Contract, gitignore, skipped-directory, stability, and cache-bound tests for [`CorpusIgnoreAdapter`].

use super::adapter::{CorpusIgnoreAdapter, read_is_stable};
use super::constants::OBSERVED_ENTRIES_CACHE;
use super::types::ObservedEntriesCache;
use super::types::ReadStability;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::factory::ignore as ignore_factory;
use crate::outbound::corpus::fixtures::contract::check;
use crate::outbound::corpus::fixtures::fake::NoopInstruments;
use crate::outbound::corpus::interface::CorpusPort as _;
use crate::outbound::corpus::types::{
    CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, FileExecutable,
    FileOrigin, FileSize, FileStat, OriginatingRoot, OwnedCorpusEntry, OwnedFileBytes, PathList,
    RootState, SkippedDirectories, Stamp, StampedEntry,
};
use instrumentation::recording::Recorder;
use ryo_language::{FilePath, ObservedEntryState, RootPath};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// Creates a temp directory populated with the standard contract files (`a/one.rs`, `b/two.rs`).
fn contract_dir() -> TempDir {
    let dir = TempDir::new().expect("create temp dir");
    fs::create_dir_all(dir.path().join("a")).expect("create dir a");
    fs::create_dir_all(dir.path().join("b")).expect("create dir b");
    fs::write(dir.path().join("a/one.rs"), b"fn one() {}\n").expect("write a/one.rs");
    fs::write(dir.path().join("b/two.rs"), b"fn two() {}\n").expect("write b/two.rs");
    dir
}

#[test]
fn passes_contract() {
    let dir = contract_dir();
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let adapter = CorpusIgnoreAdapter::new(
        root.clone(),
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    check(&adapter);

    let via_factory = ignore_factory(
        root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    check(&via_factory);
}

#[test]
fn walked_respects_gitignore_skipped_directories_and_deterministic_sort() {
    let dir = contract_dir();
    fs::write(dir.path().join(".gitignore"), b"ignored.rs\n").expect("write .gitignore");
    fs::write(dir.path().join("ignored.rs"), b"ignored").expect("write ignored.rs");
    fs::create_dir_all(dir.path().join("vendor")).expect("create vendor");
    fs::write(dir.path().join("vendor/skip.rs"), b"skip").expect("write vendor/skip.rs");
    fs::create_dir_all(dir.path().join("exact/sub")).expect("create exact/sub");
    fs::write(dir.path().join("exact/sub/drop.rs"), b"drop").expect("write exact/sub/drop.rs");
    fs::create_dir_all(dir.path().join(".git")).expect("create .git");
    fs::write(dir.path().join(".git/HEAD"), b"ref: refs/heads/main\n").expect("write .git/HEAD");

    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let skipped = SkippedDirectories(vec![
        FilePath::from(String::from("vendor")),
        FilePath::from(String::from("./exact/sub")),
    ]);
    let adapter = CorpusIgnoreAdapter::new(root, Vec::new(), skipped, NoopInstruments);
    let walked = adapter
        .inventory(CorpusListing::Walked)
        .expect("walked inventory succeeds");
    let CorpusInventory::Walked(inputs) = walked else {
        panic!("expected Walked inventory");
    };
    let paths: Vec<&str> = inputs
        .iter()
        .map(|input| match input {
            CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) => entry.path.as_ref(),
            CorpusInput::Available(OwnedCorpusEntry::Listed(_))
            | CorpusInput::ReadFailed { .. }
            | CorpusInput::Unreadable { .. } => panic!("expected stamped available entry"),
        })
        .collect();
    assert_eq!(paths, vec![".gitignore", "a/one.rs", "b/two.rs"]);
}

#[test]
fn beside_overrides_read_stat_executable_but_not_observe_entry() {
    let dir = contract_dir();
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let overlay_path = FilePath::from(String::from("given/only.rs"));
    let beside = vec![CorpusFile {
        executable: FileExecutable::PosixExecutable,
        path: overlay_path.clone(),
        bytes: OwnedFileBytes::from(b"overlay bytes".as_slice()),
    }];
    let adapter =
        CorpusIgnoreAdapter::new(root, beside, SkippedDirectories::default(), NoopInstruments);

    let read = adapter
        .read(CorpusEntry::Listed(&overlay_path))
        .expect("overlay read succeeds");
    assert_eq!(read.bytes.as_ref(), b"overlay bytes");
    assert_eq!(read.stamp.origin, FileOrigin::Given);
    assert_eq!(read.stamp.executable, FileExecutable::PosixExecutable);

    let stat = adapter.stat(&overlay_path).expect("overlay stat succeeds");
    assert!(matches!(stat, FileStat::Found(entry) if entry.stamp.origin == FileOrigin::Given));
    assert_eq!(
        adapter.executable(&overlay_path),
        Ok(FileExecutable::PosixExecutable)
    );
    assert_eq!(
        adapter.observe_entry(Path::new("given/only.rs")),
        ObservedEntryState::Missing,
        "disk observe_entry must query physical disk, not beside overlay"
    );
}

#[test]
fn stability_check_directory_stat_root_states_and_recorder_points() {
    let dir = contract_dir();
    let recorder = Recorder::default();
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let adapter = CorpusIgnoreAdapter::new(
        root.clone(),
        Vec::new(),
        SkippedDirectories::default(),
        recorder.clone(),
    );

    let dir_stat = adapter
        .stat(&FilePath::from(String::from("a")))
        .expect("stat on directory succeeds");
    assert!(
        matches!(dir_stat, FileStat::NotAFile(_)),
        "directory must return NotAFile, got {dir_stat:?}"
    );

    let one_path = FilePath::from(String::from("a/one.rs"));
    let stale_stamp = Stamp {
        origin: FileOrigin::Given,
        size: FileSize::from(999_u64),
        executable: FileExecutable::Unknown,
    };
    let stale_entry = StampedEntry {
        path: one_path.clone(),
        stamp: stale_stamp,
    };
    assert_eq!(
        read_is_stable(FileSize::from(11_u64), &stale_stamp, None),
        ReadStability::Changed
    );
    let unstable = adapter
        .read(CorpusEntry::Stamped(&stale_entry))
        .expect_err("mismatched stamp must yield Unstable");
    assert_eq!(unstable, CorpusError::Unstable { path: one_path });

    let reopened = adapter.missing_contribution(
        &OriginatingRoot::from(root),
        &FilePath::from(String::from("a/one.rs")),
    );
    assert_eq!(reopened.as_ref(), "cannot read the file");

    let file_as_root = RootPath::from(dir.path().join("a/one.rs").to_string_lossy().into_owned());
    let not_dir_adapter = CorpusIgnoreAdapter::new(
        file_as_root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    assert_eq!(not_dir_adapter.root(), RootState::NotADirectory);
    assert!(matches!(
        not_dir_adapter.inventory(CorpusListing::Walked),
        Err(CorpusError::Unreadable { .. })
    ));

    let missing_root = RootPath::from(
        dir.path()
            .join("missing-root-xyz")
            .to_string_lossy()
            .into_owned(),
    );
    let unavailable = CorpusIgnoreAdapter::new(
        missing_root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    assert!(matches!(unavailable.root(), RootState::Unavailable(_)));

    let listed = PathList::from(vec![FilePath::from(String::from("a/one.rs"))]);
    let listed_inv = adapter
        .inventory(CorpusListing::Listed(listed))
        .expect("listed inventory succeeds");
    assert!(matches!(listed_inv, CorpusInventory::Listed { .. }));

    let snapshot = recorder.snapshot().expect("balanced instrumentation spans");
    assert!(
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key("corpus.read")),
        "recorder must capture corpus.read point"
    );
}

#[test]
fn observed_entries_cache_respects_bound_constant() {
    const {
        assert!(OBSERVED_ENTRIES_CACHE > 0_usize);
    }
    let cache = ObservedEntriesCache::default();
    assert!(
        cache
            .entries
            .lock()
            .expect("lock observed cache")
            .is_empty()
    );
}
