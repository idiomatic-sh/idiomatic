//! Unit tests for `ProjectContextService` sorted lookup, duplicates, and missing states.
use super::interface::ProjectContextServicePort;
use crate::author::concepts::files::interface::FilesServicePort as _;
use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};
use crate::author::types::{PrimaryFileRole, ProjectDependencies, SourcePath};
use crate::project::concepts::inputs::interface::InputsServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;

/// Helper constructing an `EntryObservation` from a path string and state.
fn entry(path: &str, state: ObservedEntryState) -> EntryObservation {
    EntryObservation {
        path: FilePath::from(path.to_owned()),
        state,
    }
}

#[test]
fn sorted_lookup_preserves_unique_states_and_returns_unknown_for_duplicates_or_absent_paths() {
    check(&super::factory::new(Off));
}

/// Verify that the selected context borrows the original batch and resolves only unique paths.
fn check(context: &impl ProjectContextServicePort) {
    let batch = ObservedEntries::from(vec![
        entry("d.src", ObservedEntryState::Missing),
        entry("c", ObservedEntryState::Unknown),
        entry("b.src", ObservedEntryState::File),
        entry("a", ObservedEntryState::Directory),
        entry("a", ObservedEntryState::File),
    ]);
    let shared = batch.clone();
    assert!(std::ptr::eq(context.receipt(&batch), batch.as_ref()));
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
fn both_project_inputs_use_the_recorder_selected_at_registration() {
    let kit = Recorder::default();
    let inputs = ProjectDependencies {
        files: crate::author::types_test::fixture_inputs::new(kit.clone()).files(),
        context: crate::author::types_test::fixture_inputs::new(kit.clone()).context(),
    };
    let batch = ObservedEntries::from(vec![entry("a", ObservedEntryState::Directory)]);
    assert_eq!(
        inputs
            .files
            .primary_role_from_manifests(SourcePath::from("a"), std::iter::empty()),
        PrimaryFileRole::Source,
    );
    assert!(std::ptr::eq(inputs.context.receipt(&batch), batch.as_ref()));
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
