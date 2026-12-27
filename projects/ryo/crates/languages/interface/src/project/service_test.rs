//! Project inputs are selected once, worker inputs are independent per reader.
use super::interface::ProjectServicePort;
use super::types::TextRoles;
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::files::interface::FilesServicePort;
use crate::author::concepts::project_context::interface::ProjectContextServicePort;
use crate::author::concepts::shape_classes::interface::ShapeClassesServicePort as _;
use crate::author::concepts::shapes::interface::ShapesServicePort as _;
use crate::author::concepts::shapes::types::{
    PreparedShapes, ShapeClass, ShapeExtent, ShapeIndex, ShapeStep,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::{decoded, files, keys, project_context, shape_classes, shapes};
use crate::author::types::ByteSlice;
use crate::author::types::ProjectDependencies;
use crate::author::types::{
    EntryObservation, FilePath, ManifestName, ObservedEntries, ObservedEntryState, PrimaryFileRole,
    SourcePath,
};
use crate::author::types_test::author_fixture;
use ryo_table::table::types::Position;

use instrumentation::Off;
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

/// Independent project and worker observations through both typed contracts.
fn check<F, C, P, W>(service: &impl ProjectServicePort<Off, P, W>)
where
    F: FilesServicePort,
    C: ProjectContextServicePort,
    P: Fn() -> ProjectDependencies<F, C>,
{
    let inputs = service.project();
    let names = [ManifestName::from("manifest.cfg")];
    assert_eq!(
        inputs
            .files
            .primary_role_from_manifests(SourcePath::from("pkg/manifest.cfg"), names.into_iter()),
        PrimaryFileRole::Configuration,
    );
    let path = FilePath::from("pkg".to_owned());
    let batch = ObservedEntries::from(vec![EntryObservation {
        path: path.clone(),
        state: ObservedEntryState::Directory,
    }]);
    assert_eq!(
        inputs.context.state(&batch, &path),
        ObservedEntryState::Directory,
    );
}

#[test]
fn reader_bindings_preserve_the_selected_roles() {
    let projects = Cell::new(0_u32);
    let next = AtomicU32::new(11);
    let service = crate::factory::new(
        Off,
        || {
            projects.set(projects.get() + 1);
            ProjectDependencies {
                files: files::factory::new(Off),
                context: project_context::factory::new(Off),
            }
        },
        move |_| TextRoles {
            dictionaries: (),
            lookup: (),
            cells: (),
            source: (),
            diagnostics: (),
            relations: next.fetch_add(1, Ordering::Relaxed),
        },
    );
    assert_eq!(projects.get(), 0);
    check(&service);
    let selected = service.into_worker();
    assert_eq!((selected.worker)(selected.instruments).relations, 11);
    assert_eq!(projects.get(), 1);
}

#[test]
fn selected_services_classify_manifests_resolve_observations_and_index_syntax() {
    let service = super::factory::new(
        Off,
        || ProjectDependencies {
            files: files::factory::new(Off),
            context: project_context::factory::new(Off),
        },
        |kit| TextRoles {
            dictionaries: (),
            lookup: (),
            cells: (),
            source: (),
            diagnostics: (),
            relations: (
                shapes::factory::new(kit, keys::factory::new(Off)),
                decoded::factory::new(kit),
            ),
        },
    );
    let ProjectDependencies {
        files: classifier,
        context: observations,
    } = service.project();
    let selected = service.into_worker();
    let (shape_svc, decoder) = (selected.worker)(selected.instruments).relations;
    let mut buffer = FloatBuffer::empty();
    let bits = FloatBits::from((-0.0_f64).to_bits());
    assert_eq!(
        decoder.binary64_text(bits, &mut buffer),
        ryo_table::table::types::NameText::from("-0.0")
    );

    let elements = root_elements();
    let index = ShapeIndex::empty();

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
            .primary_role_from_manifests(SourcePath::from("pkg/manifest.cfg"), names.into_iter()),
        PrimaryFileRole::Configuration,
    );

    let path = FilePath::from("pkg".to_owned());
    let batch = ObservedEntries::from(vec![EntryObservation {
        path: path.clone(),
        state: ObservedEntryState::Directory,
    }]);
    assert_eq!(
        observations.state(&batch, &path),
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
    let mut elements = Elements::empty();
    let mut symbols = Symbols::empty();
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"x"[..]),
    );
    author_fixture::writer(Off).enter_node(&mut builder, 1_u16.into(), 0_u32.into());
    author_fixture::writer(Off).leave_node(&mut builder, 1_u32.into());
    elements
}
