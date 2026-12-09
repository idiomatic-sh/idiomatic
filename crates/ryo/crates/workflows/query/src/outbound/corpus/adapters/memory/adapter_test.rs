//! Contract, shared-buffer, inventory completeness, and cache-bound tests for [`CorpusMemoryAdapter`].

use super::adapter::CorpusMemoryAdapter;
use super::constants::UNKNOWN_OBSERVATIONS;
use super::types::UnknownObservations;
use crate::outbound::corpus::factory::memory as memory_factory;
use crate::outbound::corpus::fixtures::contract::check;
use crate::outbound::corpus::fixtures::fake::NoopInstruments;
use crate::outbound::corpus::interface::CorpusPort as _;
use crate::outbound::corpus::types::{
    CorpusEntry, CorpusFile, CorpusInventory, CorpusListing, ExecutablePermission, FileBytes,
    FileOrigin,
};
use ryo_language::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntryState,
    ProjectInventoryCompleteness,
};
use std::path::Path;

/// Builds the two standard contract files in memory.
fn contract_files() -> Vec<CorpusFile> {
    vec![
        CorpusFile {
            executable: ExecutablePermission::PosixNotExecutable,
            path: FilePath::from(String::from("a/one.rs")),
            bytes: FileBytes::from(b"fn one() {}\n".as_slice()),
        },
        CorpusFile {
            executable: ExecutablePermission::PosixNotExecutable,
            path: FilePath::from(String::from("b/two.rs")),
            bytes: FileBytes::from(b"fn two() {}\n".as_slice()),
        },
    ]
}

#[test]
fn passes_contract() {
    let adapter = CorpusMemoryAdapter::new(
        contract_files(),
        GivenProjectInventory::default(),
        NoopInstruments,
    );
    check(&adapter);

    let via_factory = memory_factory(
        contract_files(),
        GivenProjectInventory::default(),
        NoopInstruments,
    );
    check(&via_factory);
}

#[test]
fn given_file_bytes_are_shared_without_copy_and_stamp_is_given() {
    let adapter = CorpusMemoryAdapter::new(
        contract_files(),
        GivenProjectInventory::default(),
        NoopInstruments,
    );
    let path = FilePath::from(String::from("a/one.rs"));
    let first = adapter
        .read(CorpusEntry::Listed(&path))
        .expect("first read");
    let second = adapter
        .read(CorpusEntry::Listed(&path))
        .expect("second read");
    assert!(
        std::ptr::eq(
            first.bytes.as_ref().as_ptr(),
            second.bytes.as_ref().as_ptr()
        ),
        "repeated memory reads must share the exact same byte allocation"
    );
    assert_eq!(first.stamp.origin, FileOrigin::Given);
}

#[test]
fn completeness_and_unknown_observations_tracking() {
    let partial = CorpusMemoryAdapter::new(
        contract_files(),
        GivenProjectInventory {
            entries: vec![EntryObservation {
                path: FilePath::from(String::from("extra/cfg.toml")),
                state: ObservedEntryState::File,
            }],
            completeness: ProjectInventoryCompleteness::Partial,
        },
        NoopInstruments,
    );
    assert_eq!(
        partial.observe_entry(Path::new("extra/cfg.toml")),
        ObservedEntryState::File
    );
    assert_eq!(
        partial.observe_entry(Path::new("extra")),
        ObservedEntryState::Directory
    );
    assert_eq!(
        partial.observe_entry(Path::new("z/unknown.rs")),
        ObservedEntryState::Unknown
    );
    assert_eq!(
        partial.observe_entry(Path::new("c/unknown.rs")),
        ObservedEntryState::Unknown
    );
    let mut observed = Vec::new();
    partial.observed(|path, state| observed.push((path.to_path_buf(), state)));
    assert_eq!(
        observed,
        vec![
            (
                Path::new("c/unknown.rs").to_path_buf(),
                ObservedEntryState::Unknown
            ),
            (
                Path::new("z/unknown.rs").to_path_buf(),
                ObservedEntryState::Unknown
            ),
        ]
    );

    let complete = CorpusMemoryAdapter::new(
        contract_files(),
        GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
        },
        NoopInstruments,
    );
    assert_eq!(
        complete.observe_entry(Path::new("unlisted.rs")),
        ObservedEntryState::Missing
    );

    let mut dup_files = contract_files();
    dup_files.push(contract_files().remove(0_usize));
    let dup_adapter =
        CorpusMemoryAdapter::new(dup_files, GivenProjectInventory::default(), NoopInstruments);
    let CorpusInventory::Walked(entries) = dup_adapter
        .inventory(CorpusListing::Walked)
        .expect("walked succeeds")
    else {
        panic!("expected Walked");
    };
    assert_eq!(
        entries.len(),
        3_usize,
        "duplicates must be preserved in order"
    );
}

#[test]
fn unknown_observations_cache_respects_bound_constant() {
    const {
        assert!(UNKNOWN_OBSERVATIONS > 0_usize);
    }
    let cache = UnknownObservations::default();
    assert!(cache.paths.lock().expect("lock unknown cache").is_empty());
}
