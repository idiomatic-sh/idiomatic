//! Unit tests for `ProjectContextService` sorted lookup, duplicates, and missing states.

use super::interface::ProjectContextServicePort;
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
    check(&super::factory::new(instrumentation::Off));
}

/// Verify that the selected context borrows the original batch and resolves only unique paths.
fn check(context: &impl ProjectContextServicePort) {
    let batch = ObservedEntries::new(vec![
        entry("d.src", ObservedEntryState::Missing),
        entry("c", ObservedEntryState::Unknown),
        entry("b.src", ObservedEntryState::File),
        entry("a", ObservedEntryState::Directory),
        entry("a", ObservedEntryState::File),
    ]);
    let shared = batch.clone();
    assert!(std::ptr::eq(context.receipt(&batch), batch.as_slice()));
    let expected = [
        entry("a", ObservedEntryState::Directory),
        entry("a", ObservedEntryState::File),
        entry("b.src", ObservedEntryState::File),
        entry("c", ObservedEntryState::Unknown),
        entry("d.src", ObservedEntryState::Missing),
    ];
    assert_eq!(
        context.receipt(&batch),
        expected,
        "entries are stably sorted while retaining duplicate paths"
    );
    assert_eq!(
        context.receipt(&shared),
        expected,
        "cloned batches produce identical receipts"
    );
    assert_eq!(
        context.state(&batch, &FilePath::from("a".to_owned())),
        ObservedEntryState::Unknown,
        "duplicate path answers Unknown"
    );
    assert_eq!(
        context.state(&batch, &FilePath::from("b.src".to_owned())),
        ObservedEntryState::File,
        "unique File entry survives"
    );
    assert_eq!(
        context.state(&batch, &FilePath::from("c".to_owned())),
        ObservedEntryState::Unknown,
        "explicit Unknown stays Unknown"
    );
    assert_eq!(
        context.state(&batch, &FilePath::from("d.src".to_owned())),
        ObservedEntryState::Missing,
        "explicit Missing remains Missing"
    );
    assert_eq!(
        context.state(&batch, &FilePath::from("unlisted".to_owned())),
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
    super::service::CandidateInventory::new(&instrumentation::Off).normalize(&mut candidates);
    assert_eq!(candidates.0, [path("a/X"), path("a/x"), path("b/x")]);
    assert_eq!(before, candidates.0.as_ptr());
}

#[test]
fn both_project_inputs_use_the_recorder_selected_at_registration() {
    use crate::{
        FilesServicePort as _, PrimaryFileRole, ProjectDependencies, ProjectInputsServicePort as _,
        SourcePath,
    };
    let kit = instrumentation::recording::Recorder::default();
    let inputs = ProjectDependencies {
        files: crate::factory::new(kit.clone()).files(),
        context: crate::factory::new(kit.clone()).context(),
    };
    let batch = ObservedEntries::new(vec![entry("a", ObservedEntryState::Directory)]);
    assert_eq!(
        inputs
            .files
            .primary_role_from_manifests(SourcePath::from("a"), std::iter::empty()),
        PrimaryFileRole::Source,
    );
    assert!(std::ptr::eq(
        inputs.context.receipt(&batch),
        batch.as_slice()
    ));
    assert_eq!(
        inputs
            .context
            .state(&batch, &FilePath::from("a".to_owned())),
        ObservedEntryState::Directory
    );
    let snapshot = kit.snapshot().expect("balanced input operations");
    for point in [
        "ryo_language::author::concepts::files::service::FilesService.primary_role_from_manifests",
        "ryo_language::author::concepts::project_context::service::ProjectContextService.receipt",
        "ryo_language::author::concepts::project_context::service::ProjectContextService.state",
    ] {
        let calls = snapshot
            .threads
            .values()
            .filter_map(|thread| thread.points.get(point))
            .map(|sample| sample.calls)
            .sum::<u64>();
        assert_eq!(calls, 1, "{point}");
    }
}
