//! Behavioral checks for independently constructed inputs.

#[test]
fn selecting_one_project_input_never_constructs_its_sibling() {
    use super::interface::ProjectInputsServicePort as _;
    use crate::author::concepts::{files, project_context, shapes};
    use instrumentation::Off;
    use std::cell::Cell;

    let calls = Cell::new((0_u8, 0_u8));
    let shape_calls = Cell::new(0_u8);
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
            |kit| {
                shape_calls.set(shape_calls.get() + 1);
                shapes::factory::new(kit)
            },
            |_| "registered",
        )
    };

    assert_eq!(binding().registration(), "registered");
    let first = binding();
    assert_eq!(calls.get(), (0, 0), "construct neither until selected");
    let _classifier = first.files();
    assert_eq!(calls.get(), (1, 0), "classification needs no context");
    let _policy = binding().context();
    assert_eq!(calls.get(), (1, 1), "context needs no classifier");
    assert_eq!(shape_calls.get(), 0);
    let _index = binding().shapes();
    assert_eq!(shape_calls.get(), 1);
    assert_eq!(calls.get(), (1, 1));
}

#[test]
fn selected_services_classify_manifests_resolve_observations_and_index_syntax() {
    use crate::author::concepts::{files, project_context, shapes};
    use instrumentation::Off;

    check(
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            shapes::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            shapes::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            shapes::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            shapes::factory::new,
            |_| "registered",
        ),
    );
}

/// Each selection consumes its own binding and yields a usable project input.
fn check(
    registration: impl super::interface::ProjectInputsServicePort<Registration = &'static str>,
    classifier: impl super::interface::ProjectInputsServicePort,
    observations: impl super::interface::ProjectInputsServicePort,
    syntax: impl super::interface::ProjectInputsServicePort,
) {
    use crate::author::concepts::files::interface::FilesServicePort as _;
    use crate::author::concepts::project_context::interface::ProjectContextServicePort as _;
    use crate::author::types::{
        EntryObservation, FilePath, ManifestName, ObservedEntries, ObservedEntryState,
        PrimaryFileRole, SourcePath,
    };

    use crate::{ShapeExtent, ShapeIndex, ShapeStep, ShapesServicePort as _};
    assert_eq!(registration.registration(), "registered");
    let elements = root_elements();
    let index = ShapeIndex::default();
    assert_eq!(
        syntax
            .shapes()
            .prepare_shapes(&index, &elements, ShapeExtent::OwnTree, |_, _| {
                ShapeStep::Built
            }),
        RootClass
    );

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

/// Only the single source node belongs to this fixture's root class.
#[derive(Debug)]
struct RootClass;

impl PartialEq<RootClass> for crate::PreparedShapes<'_> {
    fn eq(&self, _: &RootClass) -> bool {
        use crate::{Position, ShapeClass, Shapes as _};
        let Self::Ready(classes) = self else {
            return false;
        };
        let root = Position::from(0_u32);
        crate::ShapesService.shape_class_at(classes, root) == ShapeClass::Class(root)
    }
}

/// Build a single root independently of the selected shape implementation.
fn root_elements() -> crate::Elements {
    use crate::{Builders as _, ByteSlice, Elements, Symbols};
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut builder = crate::BuildersService.table_builder(
        &mut elements,
        &mut symbols,
        ByteSlice::from(&b"x"[..]),
    );
    crate::BuildersService.enter_node(&mut builder, 1_u16.into(), 0_u32.into());
    crate::BuildersService.leave_node(&mut builder, 1_u32.into());
    elements
}
