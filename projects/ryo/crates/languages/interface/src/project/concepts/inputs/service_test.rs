//! Behavioral checks for independently constructed inputs.
use super::interface::ProjectInputsServicePort;
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::files::interface::FilesServicePort as _;
use crate::author::concepts::project_context::interface::ProjectContextServicePort as _;
use crate::author::concepts::shape_classes::interface::ShapeClassesServicePort as _;
use crate::author::concepts::shapes::interface::ShapesServicePort as _;
use crate::author::concepts::shapes::types::{
    PreparedShapes, ShapeClass, ShapeExtent, ShapeIndex, ShapeStep,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::{decoded, files, keys, project_context, shape_classes, shapes};
use crate::author::types::ByteSlice;
use crate::author::types::{
    EntryObservation, FilePath, ManifestName, ObservedEntries, ObservedEntryState, PrimaryFileRole,
    SourcePath,
};
use crate::author::types_test::author_fixture;
use instrumentation::Off;
use ryo_table::table::types::Position;
use std::cell::Cell;

#[test]
fn selecting_one_project_input_never_constructs_its_sibling() {
    let calls = Cell::new((0_u8, 0_u8));
    let shape_calls = Cell::new(0_u8);
    let decoder_calls = Cell::new(0_u8);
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
                shapes::factory::new(kit, keys::factory::new(Off))
            },
            |kit| {
                decoder_calls.set(decoder_calls.get() + 1);
                decoded::factory::new(kit)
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
    assert_eq!(decoder_calls.get(), 0);
    let _decoder = binding().decoded();
    assert_eq!(decoder_calls.get(), 1);
    assert_eq!(shape_calls.get(), 1);
    assert_eq!(calls.get(), (1, 1));
}

#[test]
fn selected_services_classify_manifests_resolve_observations_and_index_syntax() {
    check(
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            |kit| shapes::factory::new(kit, keys::factory::new(Off)),
            decoded::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            |kit| shapes::factory::new(kit, keys::factory::new(Off)),
            decoded::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            |kit| shapes::factory::new(kit, keys::factory::new(Off)),
            decoded::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            |kit| shapes::factory::new(kit, keys::factory::new(Off)),
            decoded::factory::new,
            |_| "registered",
        ),
        super::factory::new(
            Off,
            files::factory::new,
            project_context::factory::new,
            |kit| shapes::factory::new(kit, keys::factory::new(Off)),
            decoded::factory::new,
            |_| "registered",
        ),
    );
}

/// Each selection consumes its own binding and yields a usable project input.
fn check(
    registration: impl ProjectInputsServicePort<Registration = &'static str>,
    classifier: impl ProjectInputsServicePort,
    observations: impl ProjectInputsServicePort,
    syntax: impl ProjectInputsServicePort,
    decoder: impl ProjectInputsServicePort,
) {
    let mut buffer = FloatBuffer::default();
    let bits = FloatBits::from((-0.0_f64).to_bits());
    assert_eq!(
        decoder.decoded().binary64_text(bits, &mut buffer),
        ryo_table::table::types::NameText::from("-0.0")
    );
    assert_eq!(registration.registration(), "registered");
    let elements = root_elements();
    let index = ShapeIndex::default();
    let shape_svc = syntax.shapes();
    assert_eq!(
        shape_classes::factory::new(
            Off,
            keys::factory::new(Off),
            author_fixture::reads(),
            |at, key| {
                let _class = shape_svc.child_class(key, at);
                ShapeStep::Built
            }
        )
        .prepare_shapes(&index, &elements, ShapeExtent::OwnTree),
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
    let batch = ObservedEntries::from(vec![EntryObservation {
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

impl PartialEq<RootClass> for PreparedShapes<'_> {
    fn eq(&self, _: &RootClass) -> bool {
        let Self::Ready(classes) = self else {
            return false;
        };
        let root = Position::from(0_u32);
        shapes::factory::new(Off, keys::factory::new(Off)).shape_class_at(classes, root)
            == ShapeClass::Class(root)
    }
}

/// Build a single root independently of the selected shape implementation.
fn root_elements() -> Elements {
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut builder = author_fixture::writer(Off).table_builder(
        &mut elements,
        &mut symbols,
        ByteSlice::from(&b"x"[..]),
    );
    author_fixture::writer(Off).enter_node(&mut builder, 1_u16.into(), 0_u32.into());
    author_fixture::writer(Off).leave_node(&mut builder, 1_u32.into());
    elements
}
