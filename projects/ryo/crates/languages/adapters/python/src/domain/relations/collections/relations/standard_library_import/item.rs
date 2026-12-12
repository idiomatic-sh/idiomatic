//! Positive, platform-independent standard-library membership for real imports.
use crate::domain::model_view::types::PythonWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::Numbered;
use crate::domain::{
    nodes::types::Node,
    standard_library::{
        interface::StandardLibrary as _,
        service::StandardLibraryService,
        types::{ModulePath, StandardLibraryMembership},
    },
    syntax::types::Kind,
};

/// Reads only requested import aliases; membership is attached to the current
/// file model's configured Python target, not the process running the worker.
pub(crate) struct StandardLibraryImportItem<I>(core::marker::PhantomData<I>);

// The engine fills `standard-library-import` from the walked file: every row of the file, once.
ryo_language::fills! {
    StandardLibraryImportItem<I> => ryo_language::StandardLibraryImport, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::StandardLibraryImport as ryo_language::RelationsItem>::Row;
        let names = &mut file.buffers.text;
        for Numbered { id, .. } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(Node::Alias)) {
            let Some(found) = NameFactsService.imported(&file.syntax, id, names) else {
                continue;
            };
            match StandardLibraryService.contains(file.target, ModulePath(<&str>::from(found.target))) {
                StandardLibraryMembership::Standard => rows.write(Row {
                    occurrence: NodeService.node_cell(&file.syntax, id),
                    target: NodeService.word(words, found.target),
                    file: file.syntax.file,
                }),
                StandardLibraryMembership::Other => {}
                StandardLibraryMembership::UnverifiedRelease => rows.partial(
                    ryo_language::ReportText::from(super::constants::UNVERIFIED_CATALOG),
                    ryo_language::Missing::Any,
                ),
            }
        }
    }
}
