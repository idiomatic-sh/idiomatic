//! Unit tests for `ProjectContextService` sorted lookup, duplicates, and missing states.

use super::interface::CandidateInventory as _;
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
fn candidate_inventory_removes_nonadjacent_repeats_without_collapsing_distinct_paths() {
    let path = |text: &str| FilePath::from(text.to_owned());
    let mut candidates = crate::author::types::ProjectEntries(vec![
        path("b/x"),
        path("a/x"),
        path("b/x"),
        path("a/X"),
    ]);
    let before = candidates.0.as_ptr();
    super::service::CandidateInventoryService::new(instrumentation::Off).normalize(&mut candidates);
    assert_eq!(candidates.0, [path("a/X"), path("a/x"), path("b/x")]);
    assert_eq!(before, candidates.0.as_ptr());
}
