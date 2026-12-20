//! Contract, gitignore, skipped-directory, stability, and live observation tests for `CorpusIgnoreAdapter`.
use super::adapter;
use super::adapter::CorpusIgnoreAdapter;
use super::types::ReadStability;
#[cfg(unix)]
use super::types::{WalkItem, WalkedRoot};
use crate::outbound::corpus::constants::MAX_READ_FILE_BYTES;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::fixtures::fake::NoopInstruments;
use crate::outbound::corpus::interface::CorpusOutboundPort as _;
use crate::outbound::corpus::types::{
    ConsultedAncestor, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing,
    FileExecutable, FileOrigin, FileSize, FileStat, OwnedCorpusEntry, OwnedFileBytes, PathList,
    RootState, SkippedDirectories, Stamp, StampedEntry,
};
use instrumentation::recording::Recorder;
use ryo_language::author::types::{FilePath, ObservedEntryState, RootPath};
#[cfg(unix)]
use std::ffi::OsString;
use std::fs;
#[cfg(unix)]
use std::fs::Permissions;
use std::io::{Error as IoError, ErrorKind};
#[cfg(unix)]
use std::os::unix::ffi::OsStringExt as _;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;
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
    let adapter = super::factory::new(
        root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    crate::outbound::corpus::fixtures::contract::check(&adapter);
    #[cfg(unix)]
    {
        let path = FilePath::from("a/one.rs".to_owned());
        let native = fs::metadata(dir.path().join(path.as_ref())).expect("seed file");
        let version = adapter
            .read(CorpusEntry::Listed(&path))
            .expect("seeded file");
        let FileOrigin::Disk { identity, .. } = version.stamp.origin else {
            panic!("a disk corpus must retain native identity");
        };
        assert_eq!(identity.device.0, native.dev());
        assert_eq!(identity.inode.0, native.ino());
    }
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
    let adapter = super::factory::new(root, Vec::new(), skipped, NoopInstruments);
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
            CorpusInput::Unreadable { .. } => panic!("expected stamped available entry"),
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
    let adapter = super::factory::new(root, beside, SkippedDirectories::default(), NoopInstruments);

    let read = adapter
        .read(CorpusEntry::Listed(&overlay_path))
        .expect("overlay read succeeds");
    assert_eq!(read.bytes.as_ref(), b"overlay bytes");
    assert_eq!(read.stamp.origin, FileOrigin::Given);
    assert_eq!(read.stamp.executable, FileExecutable::PosixExecutable);

    let stat = adapter.stat(&overlay_path).expect("overlay stat succeeds");
    assert!(matches!(stat, FileStat::Found(entry) if entry.stamp.origin == FileOrigin::Given));
    assert_eq!(
        adapter.observe_entry(Path::new("given/only.rs")),
        ObservedEntryState::Missing,
        "disk observe_entry must query physical disk, not beside overlay"
    );
}

#[test]
fn parent_steps_require_existing_directories_before_root_access() {
    let dir = contract_dir();
    let corpus = |suffix: &str| {
        let root = dir.path().join(suffix);
        super::factory::new(
            RootPath::from(root.to_str().expect("UTF-8 tempdir").to_owned()),
            Vec::new(),
            SkippedDirectories::default(),
            NoopInstruments,
        )
    };
    let missing = IoError::from(ErrorKind::NotFound).to_string();
    for suffix in [
        "missing/../a",
        "missing/sub/..",
        "missing/sub/../../a",
        "b/two.rs/../../a",
    ] {
        let invalid = corpus(suffix);
        assert!(
            matches!(invalid.root(), RootState::Unavailable(reason) if reason.as_ref() == missing)
        );
        assert!(matches!(invalid.inventory(CorpusListing::Walked),
            Err(CorpusError::Unreadable { reason, .. }) if reason.as_ref().ends_with(&missing)));
    }
    let valid = corpus("b/..");
    assert_eq!(valid.root(), RootState::Usable);
    assert!(matches!(valid.inventory(CorpusListing::Walked),
        Ok(CorpusInventory::Walked(inputs)) if inputs.len() == 2));
}

#[test]
fn stability_check_directory_stat_root_states_and_recorder_points() {
    let dir = contract_dir();
    let recorder = Recorder::default();
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let adapter = super::factory::new(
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
        adapter::read_is_stable_for_test(FileSize::from(11_u64), &stale_stamp, None),
        ReadStability::Changed
    );
    let unstable = adapter
        .read(CorpusEntry::Stamped(&stale_entry))
        .expect_err("mismatched stamp must yield Unstable");
    assert_eq!(unstable, CorpusError::Unstable { path: one_path });

    let file_as_root = RootPath::from(dir.path().join("a/one.rs").to_string_lossy().into_owned());
    let not_dir_adapter = super::factory::new(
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
    let unavailable = super::factory::new(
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
fn ignore_observes_live_filesystem_changes_and_enforces_beside_stamp_stability() {
    let dir = contract_dir();
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let overlay_path = FilePath::from(String::from("overlay/file.rs"));
    let beside = vec![CorpusFile {
        executable: FileExecutable::PosixNotExecutable,
        path: overlay_path.clone(),
        bytes: OwnedFileBytes::from(b"fn overlay() {}\n".as_slice()),
    }];
    let adapter =
        CorpusIgnoreAdapter::new(root, beside, SkippedDirectories::default(), NoopInstruments);
    let stale_overlay = StampedEntry {
        path: overlay_path.clone(),
        stamp: Stamp {
            origin: FileOrigin::Given,
            size: FileSize::from(999_u64),
            executable: FileExecutable::PosixNotExecutable,
        },
    };
    assert_eq!(
        adapter.read(CorpusEntry::Stamped(&stale_overlay)),
        Err(CorpusError::Unstable { path: overlay_path }),
        "beside overlay read must enforce expected_stamp identically to disk and memory"
    );

    assert_eq!(
        adapter.observe_entry(Path::new("a/one.rs")),
        ObservedEntryState::File
    );
    assert_eq!(
        adapter.observe_entry(Path::new("marker.txt")),
        ObservedEntryState::Missing
    );
    fs::write(dir.path().join("marker.txt"), b"created\n").expect("create marker.txt");
    assert_eq!(
        adapter.observe_entry(Path::new("marker.txt")),
        ObservedEntryState::File,
        "newly created file must be observed immediately on the same adapter"
    );
    fs::remove_file(dir.path().join("marker.txt")).expect("remove marker.txt");
    assert_eq!(
        adapter.observe_entry(Path::new("marker.txt")),
        ObservedEntryState::Missing,
        "deleted file must be observed as Missing immediately on the same adapter"
    );
}

#[test]
fn read_size_ceiling_accepts_only_sizes_within_limit() {
    let huge_path = FilePath::from(String::from("huge.bin"));
    adapter::check_read_size_ceiling_for_test(&huge_path, FileSize::from(MAX_READ_FILE_BYTES))
        .expect("exact MAX_READ_FILE_BYTES boundary must pass");
    let oversized = FileSize::from(MAX_READ_FILE_BYTES.saturating_add(1_u64));
    assert_eq!(
        adapter::check_read_size_ceiling_for_test(&huge_path, oversized),
        Err(CorpusError::TooLarge {
            path: huge_path.clone(),
            size: oversized,
        })
    );
    assert_eq!(
        adapter::check_read_size_ceiling_for_test(&huge_path, FileSize::from(u64::MAX)),
        Err(CorpusError::TooLarge {
            path: huge_path,
            size: FileSize::from(u64::MAX),
        })
    );
}

#[test]
fn rejects_path_traversal_and_absolute_paths_and_non_regular_files() {
    let dir = contract_dir();
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let adapter = super::factory::new(
        root.clone(),
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );

    let traversal = FilePath::from(String::from("../escape.txt"));
    let absolute = FilePath::from(String::from("/etc/passwd"));
    for bad in [&traversal, &absolute] {
        assert!(
            matches!(
                adapter.read(CorpusEntry::Listed(bad)),
                Err(CorpusError::Unreadable { .. })
            ),
            "read must reject escaping/absolute path {bad:?}"
        );
        assert!(
            matches!(adapter.stat(bad), Err(CorpusError::Unreadable { .. })),
            "stat must reject escaping/absolute path {bad:?}"
        );
        assert_eq!(
            adapter.observe_entry(Path::new(bad.as_ref())),
            ObservedEntryState::Unknown,
            "observe_entry must reject escaping/absolute path {bad:?} as Unknown"
        );
    }

    // Reading a directory via Listed must fail cleanly as Unreadable (M13).
    let subdir = FilePath::from(String::from("a"));
    assert!(
        matches!(
            adapter.read(CorpusEntry::Listed(&subdir)),
            Err(CorpusError::Unreadable { .. })
        ),
        "reading a directory must fail cleanly as Unreadable"
    );
}

#[test]
fn parent_gitignore_does_not_hide_corpus_files_and_malformed_gitignore_does_not_abort_walk() {
    let parent = TempDir::new().expect("create parent temp dir");
    fs::write(parent.path().join(".gitignore"), b"*\n").expect("write parent wildcard gitignore");

    let child = parent.path().join("project");
    fs::create_dir_all(child.join(".git")).expect("create child/.git");
    fs::create_dir_all(child.join("sub")).expect("create child/sub");
    fs::write(child.join("keep.txt"), b"hello").expect("write keep.txt");
    fs::write(child.join("sub/nested.txt"), b"world").expect("write nested.txt");
    // Reversed character range `[z-a]` in `.gitignore` triggers a real globset/ignore parse error
    // without aborting the walk (B6).
    fs::write(child.join("sub/.gitignore"), b"[z-a]\n").expect("write bad gitignore");

    let root = RootPath::from(child.to_string_lossy().into_owned());
    let adapter = super::factory::new(
        root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    let walked = adapter
        .inventory(CorpusListing::Walked)
        .expect("walk must succeed despite parent gitignore and malformed child gitignore");
    let CorpusInventory::Walked(inputs) = walked else {
        panic!("expected Walked inventory");
    };
    let available: Vec<&str> = inputs
        .iter()
        .filter_map(|input| match input {
            CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) => Some(entry.path.as_ref()),
            CorpusInput::Unreadable { .. } => None,
        })
        .collect();
    assert!(
        available.contains(&"keep.txt") && available.contains(&"sub/nested.txt"),
        "parent .gitignore must not hide child corpus files; got {available:?}"
    );
    let unreadable_count = inputs
        .iter()
        .filter(|input| matches!(input, CorpusInput::Unreadable { .. }))
        .count();
    assert!(
        unreadable_count >= 1_usize,
        "malformed .gitignore must surface as per-entry CorpusInput::Unreadable"
    );
}

#[cfg(unix)]
fn check_unix_non_utf8_and_fifo() {
    struct RestorePermissions(PathBuf);
    impl Drop for RestorePermissions {
        fn drop(&mut self) {
            drop(fs::set_permissions(
                &self.0,
                Permissions::from_mode(0o755_u32),
            ));
        }
    }

    let dir = TempDir::new().expect("create unix temp dir");
    fs::write(dir.path().join("good.txt"), b"ok").expect("write good.txt");

    // Unreadable subdirectory must emit CorpusInput::Unreadable without aborting walk (B6).
    let locked_dir = dir.path().join("locked_subdir");
    fs::create_dir_all(&locked_dir).expect("create locked_subdir");
    fs::write(locked_dir.join("hidden.txt"), b"secret").expect("write hidden.txt");
    fs::set_permissions(&locked_dir, Permissions::from_mode(0o000_u32))
        .expect("chmod 000 locked_subdir");
    let _restore = RestorePermissions(locked_dir.clone());

    // Non-UTF-8 filename emits CorpusInput::Unreadable without failing walk (M12).
    let non_utf8_name = OsString::from_vec(vec![b'b', b'a', b'd', 0xff_u8, b'.', b't', b'x', b't']);
    let stamp = Stamp {
        origin: FileOrigin::Given,
        size: FileSize::from(5_u64),
        executable: FileExecutable::Unknown,
    };
    let item = WalkItem::from((Path::new(&non_utf8_name), stamp));
    let converted = Vec::<CorpusInput>::from(WalkedRoot::from_iter([item]));
    assert!(
        matches!(
            converted.as_slice(),
            [CorpusInput::Unreadable { path, reason }]
                if path.as_ref() == "bad\u{fffd}.txt" && reason.as_ref() == "path is not valid UTF-8"
        ),
        "unexpected inventory: {converted:?}"
    );

    // APFS rejects invalid UTF-8 before the walker can observe a directory entry.
    #[cfg(not(target_os = "macos"))]
    fs::write(dir.path().join(&non_utf8_name), b"bytes").expect("write non-utf8 file");

    // Named FIFO must be rejected immediately by `read` without blocking (M13).
    let fifo_path = dir.path().join("pipe.fifo");
    let status = Command::new("mkfifo")
        .arg(&fifo_path)
        .status()
        .expect("invoke mkfifo");
    assert!(status.success(), "mkfifo must succeed");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let adapter = super::factory::new(
        root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    assert_eq!(
        adapter.observe_entry(Path::new(&non_utf8_name)),
        ObservedEntryState::Unknown
    );
    let walked = adapter
        .inventory(CorpusListing::Walked)
        .expect("walk with unreadable entries succeeds");
    let CorpusInventory::Walked(inputs) = walked else {
        panic!("expected Walked inventory");
    };
    assert!(
        inputs.iter().any(|input| matches!(
            input,
            CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) if entry.path.as_ref() == "good.txt"
        )),
        "good.txt must still be discovered"
    );
    assert!(
        inputs.iter().any(|input| matches!(
            input,
            CorpusInput::Unreadable { path, .. } if path.as_ref().contains("locked_subdir")
        )),
        "unreadable subdirectory must surface as per-entry CorpusInput::Unreadable: {inputs:?}"
    );
    #[cfg(not(target_os = "macos"))]
    assert!(
        inputs.iter().any(|input| matches!(
            input,
            CorpusInput::Unreadable { reason, .. } if reason.as_ref().contains("UTF-8")
        )),
        "non-UTF-8 path must surface as CorpusInput::Unreadable: {inputs:?}"
    );
    let fifo_rel = FilePath::from(String::from("pipe.fifo"));
    assert!(
        matches!(
            adapter.read(CorpusEntry::Listed(&fifo_rel)),
            Err(CorpusError::Unreadable { .. })
        ),
        "FIFO must fail immediately as Unreadable without hanging"
    );
}

#[cfg(not(unix))]
fn check_unix_non_utf8_and_fifo() {}

#[test]
fn non_utf8_paths_and_non_regular_files_fail_cleanly() {
    check_unix_non_utf8_and_fifo();
}

#[test]
fn consulted_ancestor_validates_parent_dependency_without_widening_containment() {
    let outer = TempDir::new().expect("create outer temp dir");
    let repo = outer.path().join("repo");
    fs::create_dir_all(&repo).expect("create repo dir");
    fs::write(repo.join("sample.txt"), b"ok\n").expect("write sample.txt");

    let root = RootPath::from(repo.to_string_lossy().into_owned());
    let adapter = super::factory::new(
        root,
        Vec::new(),
        SkippedDirectories::default(),
        NoopInstruments,
    );
    let ancestor = FilePath::from(String::from("../.workspace/settings.cfg"));

    // Containment on observe_entry / stat / read stays strictly closed.
    assert_eq!(
        adapter.observe_entry(Path::new(ancestor.as_ref())),
        ObservedEntryState::Unknown
    );
    drop(
        adapter
            .stat(&ancestor)
            .expect_err("stat must reject ancestor path"),
    );
    drop(
        adapter
            .read(CorpusEntry::Listed(&ancestor))
            .expect_err("read must reject ancestor path"),
    );

    // Missing ancestor file validates as Missing.
    assert_eq!(
        adapter.consulted_ancestor(&ancestor),
        ConsultedAncestor::Missing
    );

    // Present ancestor file validates with exact 128-bit FNV-1a fingerprint and changes on edit.
    let cfg_dir = outer.path().join(".workspace");
    fs::create_dir_all(&cfg_dir).expect("create outer/.workspace");
    let cfg_path = cfg_dir.join("settings.cfg");
    fs::write(&cfg_path, b"[section]\nvalue = \"v1\"\n").expect("write config v1");
    let first = adapter.consulted_ancestor(&ancestor);
    let ConsultedAncestor::Present(fp_v1) = first else {
        panic!("expected Present for existing ancestor file, got {first:?}");
    };
    fs::write(&cfg_path, b"[section]\nvalue = \"v2\"\n").expect("write config v2");
    let second = adapter.consulted_ancestor(&ancestor);
    let ConsultedAncestor::Present(fp_v2) = second else {
        panic!("expected Present after edit, got {second:?}");
    };
    assert_ne!(fp_v1, fp_v2);

    // Non-file ancestor (directory), in-root path, absolute path, and embedded `..` are Unverifiable.
    assert_eq!(
        adapter.consulted_ancestor(&FilePath::from(String::from("../.workspace"))),
        ConsultedAncestor::Unverifiable
    );
    assert_eq!(
        adapter.consulted_ancestor(&FilePath::from(String::from("sample.txt"))),
        ConsultedAncestor::Unverifiable
    );
    assert_eq!(
        adapter.consulted_ancestor(&FilePath::from(String::from(
            "../a/../.workspace/settings.cfg"
        ))),
        ConsultedAncestor::Unverifiable
    );
    assert_eq!(
        adapter.consulted_ancestor(&FilePath::from(String::from("/etc/passwd"))),
        ConsultedAncestor::Unverifiable
    );
    #[cfg(unix)]
    {
        let link = cfg_dir.join("settings");
        std::os::unix::fs::symlink(&cfg_path, &link).expect("create ancestor symlink");
        assert_eq!(
            adapter.consulted_ancestor(&FilePath::from(String::from("../.workspace/settings"))),
            ConsultedAncestor::Unverifiable
        );
    }
}
