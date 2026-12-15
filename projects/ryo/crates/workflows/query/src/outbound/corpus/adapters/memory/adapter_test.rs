//! Contract, shared-buffer, inventory completeness, and cache-bound tests for `CorpusMemoryAdapter`.
use super::adapter;
use super::constants::UNKNOWN_OBSERVATIONS;
use super::types::UnknownObservations;
use crate::outbound::corpus::constants::MAX_READ_FILE_BYTES;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::factory as corpus_factory;
use crate::outbound::corpus::fixtures::fake::NoopInstruments;
use crate::outbound::corpus::interface::CorpusOutboundPort as _;
use crate::outbound::corpus::types::{
    CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing, FileExecutable,
    FileOrigin, FileSize, ObservationLimit, ObservationStatus, OwnedCorpusEntry, OwnedFileBytes,
    Stamp, StampedEntry,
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
            executable: FileExecutable::PosixNotExecutable,
            path: FilePath::from(String::from("a/one.rs")),
            bytes: OwnedFileBytes::from(b"fn one() {}\n".as_slice()),
        },
        CorpusFile {
            executable: FileExecutable::PosixNotExecutable,
            path: FilePath::from(String::from("b/two.rs")),
            bytes: OwnedFileBytes::from(b"fn two() {}\n".as_slice()),
        },
    ]
}

#[test]
fn passes_contract() {
    let adapter = super::factory::new(
        contract_files(),
        GivenProjectInventory::default(),
        UnknownObservations::default(),
        NoopInstruments,
    );
    crate::outbound::corpus::fixtures::contract::check(&adapter);

    let via_factory = corpus_factory::memory(
        contract_files(),
        GivenProjectInventory::default(),
        NoopInstruments,
    );
    crate::outbound::corpus::fixtures::contract::check(&via_factory);
}

#[test]
fn given_file_bytes_are_shared_without_copy_and_stamp_is_given() {
    let adapter = corpus_factory::memory(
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
    let partial = corpus_factory::memory(
        contract_files(),
        GivenProjectInventory {
            entries: vec![EntryObservation {
                path: FilePath::from(String::from("extra/cfg.txt")),
                state: ObservedEntryState::File,
            }],
            completeness: ProjectInventoryCompleteness::Partial,
        },
        NoopInstruments,
    );
    assert_eq!(
        partial.observe_entry(Path::new("extra/cfg.txt")),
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

    let complete = corpus_factory::memory(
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
        corpus_factory::memory(dup_files, GivenProjectInventory::default(), NoopInstruments);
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
fn duplicate_paths_resolve_consistently_last_wins() {
    // Duplicate paths resolve consistently (last-wins) between inventory, stat, and stamped read.
    let dup_pair = corpus_factory::memory(
        vec![
            CorpusFile {
                executable: FileExecutable::PosixNotExecutable,
                path: FilePath::from(String::from("dup.rs")),
                bytes: OwnedFileBytes::from(b"x".as_slice()),
            },
            CorpusFile {
                executable: FileExecutable::PosixNotExecutable,
                path: FilePath::from(String::from("dup.rs")),
                bytes: OwnedFileBytes::from(b"yy".as_slice()),
            },
        ],
        GivenProjectInventory::default(),
        NoopInstruments,
    );
    let CorpusInventory::Walked(dup_entries) = dup_pair
        .inventory(CorpusListing::Walked)
        .expect("walked dup succeeds")
    else {
        panic!("expected Walked");
    };
    let last_entry = dup_entries.last().expect("last duplicate entry");
    let CorpusInput::Available(OwnedCorpusEntry::Stamped(last_stamped)) = last_entry else {
        panic!("expected Available Stamped");
    };
    let read_dup = dup_pair
        .read(CorpusEntry::Stamped(last_stamped))
        .expect("last-wins duplicate stamp must read cleanly without spurious Unstable");
    assert_eq!(read_dup.bytes.as_ref(), b"yy");
}

#[test]
fn unknown_observations_cache_respects_bound_constant() {
    const {
        assert!(UNKNOWN_OBSERVATIONS > 65_536_usize);
    }
    let cache = UnknownObservations::default();
    assert!(
        cache
            .state
            .lock()
            .expect("lock unknown cache")
            .paths
            .is_empty()
    );
}

#[test]
fn memory_enforces_max_read_file_bytes_and_stamp_stability_and_non_silent_cap() {
    let path = FilePath::from(String::from("big.rs"));
    let stamp = Stamp {
        origin: FileOrigin::Given,
        size: FileSize::from(MAX_READ_FILE_BYTES),
        executable: FileExecutable::PosixNotExecutable,
    };
    let max_size = FileSize::from(MAX_READ_FILE_BYTES);
    adapter::validate_memory_read(&path, max_size, &stamp, Some(&stamp), max_size)
        .expect("exact MAX_READ_FILE_BYTES boundary must succeed");

    let oversized = FileSize::from(MAX_READ_FILE_BYTES.saturating_add(1_u64));
    assert_eq!(
        adapter::validate_memory_read(&path, oversized, &stamp, None, max_size),
        Err(CorpusError::TooLarge {
            path: path.clone(),
            size: oversized,
        }),
        "length exceeding MAX_READ_FILE_BYTES must fail closed with TooLarge"
    );
    assert_eq!(
        adapter::validate_memory_read(&path, FileSize::from(u64::MAX), &stamp, None, max_size),
        Err(CorpusError::TooLarge {
            path: path.clone(),
            size: FileSize::from(u64::MAX),
        })
    );

    let observations = UnknownObservations {
        limit: ObservationLimit(2_usize),
        ..UnknownObservations::default()
    };
    let adapter = super::factory::new(
        contract_files(),
        GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::Partial,
        },
        &observations,
        NoopInstruments,
    );
    let stale = StampedEntry {
        path: FilePath::from(String::from("a/one.rs")),
        stamp: Stamp {
            origin: FileOrigin::Given,
            size: FileSize::from(999_u64),
            executable: FileExecutable::PosixNotExecutable,
        },
    };
    assert_eq!(
        adapter.read(CorpusEntry::Stamped(&stale)),
        Err(CorpusError::Unstable {
            path: stale.path.clone(),
        })
    );

    assert_eq!(
        observations.state.lock().expect("observation state").status,
        ObservationStatus::Complete
    );
    assert_eq!(
        adapter.observe_entry(Path::new("u1.rs")),
        ObservedEntryState::Unknown
    );
    assert_eq!(
        adapter.observe_entry(Path::new("u2.rs")),
        ObservedEntryState::Unknown
    );
    assert_eq!(
        observations.state.lock().expect("observation state").status,
        ObservationStatus::Complete
    );
    assert_eq!(
        adapter.observe_entry(Path::new("u3.rs")),
        ObservedEntryState::Unknown
    );
    assert_eq!(
        observations.state.lock().expect("observation state").status,
        ObservationStatus::Capped,
        "exceeding observation cap must mark status Capped rather than truncating silently"
    );
    let mut seen = Vec::new();
    adapter.observed(|entry_path, state| seen.push((entry_path.to_path_buf(), state)));
    assert_eq!(seen.len(), 2_usize);
}

#[test]
fn default_cache_retains_more_than_65536_observations() {
    let large_observations = UnknownObservations::default();
    let large = super::factory::new(
        contract_files(),
        GivenProjectInventory {
            entries: Vec::new(),
            completeness: ProjectInventoryCompleteness::Partial,
        },
        &large_observations,
        NoopInstruments,
    );
    let count = 66_000_usize;
    for idx in 0_usize..count {
        let candidate = format!("dir/f{idx}.rs");
        assert_eq!(
            large.observe_entry(Path::new(&candidate)),
            ObservedEntryState::Unknown
        );
    }
    assert_eq!(
        large_observations
            .state
            .lock()
            .expect("observation state")
            .status,
        ObservationStatus::Complete
    );
    let mut observed_count = 0_usize;
    large.observed(|_entry_path, _state| observed_count += 1_usize);
    assert_eq!(
        observed_count, count,
        "large corpus must not silently truncate at 65,536 observations"
    );
}
