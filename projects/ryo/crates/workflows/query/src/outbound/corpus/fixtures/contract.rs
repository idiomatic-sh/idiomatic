//! Shared behavioral contract that every `CorpusOutboundPort` adapter and fake must pass.

use super::super::errors::CorpusError;
use super::super::interface::CorpusOutboundPort;
use super::super::types::{
    ConsultedAncestor, CorpusEntry, CorpusInput, CorpusInventory, CorpusListing, FileExecutable,
    FileSize, FileStat, OwnedCorpusEntry, PathList, RequestRoot, RootState, Stamp, StampedEntry,
};
use ryo_language::author::types::{FilePath, ObservedEntryState, RootPath};
use std::path::Path;

/// Verifies `root`, `inventory` (walked and listed), and `read` behavior.
fn check_inventory_and_reads(adapter: &impl CorpusOutboundPort) {
    assert_eq!(
        adapter.root(),
        RootState::Usable,
        "contract corpus root must be usable"
    );

    let walked = adapter
        .inventory(CorpusListing::Walked)
        .expect("walked inventory succeeds");
    let CorpusInventory::Walked(walked_inputs) = walked else {
        panic!("walked request must answer CorpusInventory::Walked");
    };
    // Both fixtures have 12 bytes. A substituted file must fail even if all counts agree.
    let expected = [
        ("a/one.rs", b"fn one() {}\n"),
        ("b/two.rs", b"fn two() {}\n"),
    ];
    assert_eq!(walked_inputs.len(), expected.len());
    for (input, (path, bytes)) in walked_inputs.iter().zip(expected) {
        let CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) = input else {
            panic!("unexpected walked entry {input:?}");
        };
        assert_eq!(entry.path.as_ref(), path);
        let version = adapter
            .read(CorpusEntry::Listed(&entry.path))
            .expect("read walked file");
        assert_eq!(version.bytes.as_ref(), bytes, "wrong bytes at {path}");
        assert_eq!(version.stamp, entry.stamp);
        assert_eq!(u64::from(entry.stamp.size), 12_u64);
        assert_eq!(
            adapter.stat(&entry.path),
            Ok(FileStat::Found(entry.clone()))
        );
    }

    let listed_paths = PathList::from(vec![
        FilePath::from(String::from("b/two.rs")),
        FilePath::from(String::from("a/one.rs")),
    ]);
    let listed = adapter
        .inventory(CorpusListing::Listed(listed_paths.clone()))
        .expect("listed inventory succeeds");
    let CorpusInventory::Listed { paths, .. } = listed else {
        panic!("listed request must answer CorpusInventory::Listed");
    };
    assert_eq!(
        paths, listed_paths,
        "listed inventory must preserve exact caller path order"
    );

    let missing_path = FilePath::from(String::from("no/such.rs"));
    let missing_err = adapter
        .read(CorpusEntry::Listed(&missing_path))
        .expect_err("reading missing path must fail");
    assert!(
        matches!(&missing_err, CorpusError::Missing { path, .. } if *path == missing_path),
        "missing read must answer CorpusError::Missing, got {missing_err:?}"
    );
}

/// Verifies `stat`, `executable`, `missing_contribution`, `observe_entry`, and `observed`.
fn check_metadata_and_observations(adapter: &impl CorpusOutboundPort) {
    let one_path = FilePath::from(String::from("a/one.rs"));
    let missing_path = FilePath::from(String::from("no/such.rs"));
    let version = adapter
        .read(CorpusEntry::Listed(&one_path))
        .expect("reading seeded file succeeds");

    let stat_found = adapter
        .stat(&one_path)
        .expect("stat on seeded file succeeds");
    let FileStat::Found(stamped_one) = stat_found else {
        panic!("stat on seeded file must return Found, got {stat_found:?}");
    };
    assert_eq!(stamped_one.path, one_path);

    // Reading with the matching stat stamp must succeed and return identical bytes.
    let stamped_read = adapter
        .read(CorpusEntry::Stamped(&stamped_one))
        .expect("stamped read with matching stamp succeeds");
    assert_eq!(stamped_read.bytes.as_ref(), version.bytes.as_ref());
    assert_eq!(stamped_read.stamp, stamped_one.stamp);

    // Reading with a mismatched size or executable flag must fail closed with CorpusError::Unstable.
    let wrong_size = StampedEntry {
        path: one_path.clone(),
        stamp: Stamp {
            size: FileSize::from(u64::from(stamped_one.stamp.size).saturating_add(1_u64)),
            ..stamped_one.stamp
        },
    };
    assert_eq!(
        adapter
            .read(CorpusEntry::Stamped(&wrong_size))
            .expect_err("mismatched stamp size must answer Unstable"),
        CorpusError::Unstable {
            path: one_path.clone()
        }
    );
    let flipped_exec = match stamped_one.stamp.executable {
        FileExecutable::PosixExecutable => FileExecutable::PosixNotExecutable,
        FileExecutable::PosixNotExecutable
        | FileExecutable::Unknown
        | FileExecutable::Unsupported => FileExecutable::PosixExecutable,
    };
    let wrong_exec = StampedEntry {
        path: one_path.clone(),
        stamp: Stamp {
            executable: flipped_exec,
            ..stamped_one.stamp
        },
    };
    assert_eq!(
        adapter
            .read(CorpusEntry::Stamped(&wrong_exec))
            .expect_err("mismatched executable flag must answer Unstable"),
        CorpusError::Unstable {
            path: one_path.clone()
        }
    );
    assert_eq!(
        adapter
            .stat(&missing_path)
            .expect("stat on missing file returns Missing without error"),
        FileStat::Missing,
        "stat on absent path must answer FileStat::Missing"
    );
    assert_eq!(
        adapter.observe_entry(Path::new("a/one.rs")),
        ObservedEntryState::File,
        "observe_entry must report File for seeded file"
    );
    assert_eq!(
        adapter.observe_entry(Path::new("a")),
        ObservedEntryState::Directory,
        "observe_entry must report Directory for parent directory"
    );
    assert_eq!(
        adapter.consulted_ancestor(&one_path),
        ConsultedAncestor::Unverifiable,
        "consulted_ancestor must reject in-root paths without leading parent segments"
    );
    assert_eq!(
        adapter.consulted_ancestor(&FilePath::from(String::from("../a/../b"))),
        ConsultedAncestor::Unverifiable,
        "consulted_ancestor must reject embedded parent traversal after normal segments"
    );
    let empty_root = adapter.for_root(RequestRoot::from(RootPath::from(String::new())));
    assert!(
        matches!(empty_root.root(), RootState::Unavailable(_)),
        "re-rooting to an empty path must report RootState::Unavailable, got {:?}",
        empty_root.root()
    );
}

/// Runs the shared `CorpusOutboundPort` contract against an adapter provisioned with `a/one.rs`
/// containing `"fn one() {}\n"` and `b/two.rs` containing `"fn two() {}\n"`.
pub(crate) fn check(adapter: &impl CorpusOutboundPort) {
    check_inventory_and_reads(adapter);
    check_metadata_and_observations(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
