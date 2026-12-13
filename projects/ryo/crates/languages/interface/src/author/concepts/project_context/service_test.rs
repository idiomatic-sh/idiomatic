//! Unit tests for `ProjectContextService` sorted lookup, duplicates, and missing states.

use super::interface::ProjectContext as _;
use super::service::ProjectContextService;
use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};

/// Helper constructing an `EntryObservation` from a path string and state.
fn entry(path: &str, state: ObservedEntryState) -> EntryObservation {
    EntryObservation {
        path: FilePath::from(path.to_owned()),
        state,
    }
}

#[test]
fn sorted_lookup_preserves_unique_states_and_returns_unknown_for_duplicates_or_absent_paths() {
    let batch = ObservedEntries::new(vec![
        entry("d.src", ObservedEntryState::Missing),
        entry("c", ObservedEntryState::Unknown),
        entry("b.src", ObservedEntryState::File),
        entry("a", ObservedEntryState::Directory),
        entry("a", ObservedEntryState::File),
    ]);
    let shared = batch.clone();
    let ordered: Vec<&str> = ProjectContextService
        .entries(&batch)
        .iter()
        .map(|each| each.path.as_ref())
        .collect();
    assert_eq!(
        ordered,
        vec!["a", "a", "b.src", "c", "d.src"],
        "entries are stably sorted while retaining duplicate paths"
    );
    assert_eq!(
        ProjectContextService.receipt(&batch),
        ProjectContextService.receipt(&shared),
        "cloned batches produce identical receipts"
    );
    assert_eq!(
        ProjectContextService.state(&batch, &FilePath::from("a".to_owned())),
        ObservedEntryState::Unknown,
        "duplicate path answers Unknown"
    );
    assert_eq!(
        ProjectContextService.state(&batch, &FilePath::from("b.src".to_owned())),
        ObservedEntryState::File,
        "unique File entry survives"
    );
    assert_eq!(
        ProjectContextService.state(&batch, &FilePath::from("c".to_owned())),
        ObservedEntryState::Unknown,
        "explicit Unknown stays Unknown"
    );
    assert_eq!(
        ProjectContextService.state(&batch, &FilePath::from("d.src".to_owned())),
        ObservedEntryState::Missing,
        "explicit Missing remains Missing"
    );
    assert_eq!(
        ProjectContextService.state(&batch, &FilePath::from("unlisted".to_owned())),
        ObservedEntryState::Unknown,
        "unobserved path answers Unknown"
    );
}

#[test]
fn borrowed_entries_and_owned_receipts_keep_conflicting_states_in_order() {
    use super::service::ProjectReceiptService;
    use crate::connection::concepts::project_receipt::interface::ProjectReceiptServicePort as _;

    let reader = ProjectReceiptService::new(ProjectContextService, instrumentation::Off);
    let batch = ObservedEntries::new(vec![
        entry("src/lib.rs", ObservedEntryState::File),
        entry("src", ObservedEntryState::Directory),
        entry("src/lib.rs", ObservedEntryState::Missing),
    ]);
    let expected = [
        entry("src", ObservedEntryState::Directory),
        entry("src/lib.rs", ObservedEntryState::File),
        entry("src/lib.rs", ObservedEntryState::Missing),
    ];
    assert_eq!(reader.entries(&batch), expected);
    assert_eq!(reader.receipt(&batch), expected);
}
