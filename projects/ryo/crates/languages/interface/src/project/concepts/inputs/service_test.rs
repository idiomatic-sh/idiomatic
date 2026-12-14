//! Behavioral checks for independently constructed inputs.

#[test]
fn selecting_one_project_input_never_constructs_its_sibling() {
    use super::interface::ProjectInputsServicePort as _;
    use crate::author::concepts::{files, project_context};
    use instrumentation::Off;
    use std::cell::Cell;

    let calls = Cell::new((0_u8, 0_u8));
    let binding = || {
        super::factory::new(
            Off,
            |kit| {
                let (count, other) = calls.get();
                calls.set((count + 1, other));
                files::factory::new(kit)
            },
            |kit| {
                let (other, count) = calls.get();
                calls.set((other, count + 1));
                project_context::factory::new(kit)
            },
        )
    };

    let first = binding();
    assert_eq!(calls.get(), (0, 0), "construct neither until selected");
    let _classifier = first.files();
    assert_eq!(calls.get(), (1, 0), "classification needs no context");
    let _policy = binding().context();
    assert_eq!(calls.get(), (1, 1), "context needs no classifier");
}

#[test]
fn selected_inputs_classify_manifests_and_resolve_observed_paths() {
    use crate::author::concepts::{files, project_context};
    use instrumentation::Off;

    check(
        super::factory::new(Off, files::factory::new, project_context::factory::new),
        super::factory::new(Off, files::factory::new, project_context::factory::new),
    );
}

/// Each selection consumes its own binding and yields a usable project input.
fn check(
    classifier: impl super::interface::ProjectInputsServicePort,
    observations: impl super::interface::ProjectInputsServicePort,
) {
    use crate::author::concepts::files::interface::FilesServicePort as _;
    use crate::author::concepts::project_context::interface::ProjectContextServicePort as _;
    use crate::author::types::{
        EntryObservation, FilePath, ManifestName, ObservedEntries, ObservedEntryState,
        PrimaryFileRole, SourcePath,
    };

    let names = [ManifestName::from("manifest.cfg")];
    assert_eq!(
        classifier
            .files()
            .primary_role_from_manifests(SourcePath::from("pkg/manifest.cfg"), names.into_iter()),
        PrimaryFileRole::Configuration,
    );

    let path = FilePath::from("pkg".to_owned());
    let batch = ObservedEntries::new(vec![EntryObservation {
        path: path.clone(),
        state: ObservedEntryState::Directory,
    }]);
    assert_eq!(
        observations.context().state(&batch, &path),
        ObservedEntryState::Directory,
    );
}
