//! The `static_import` relation of the language: each name a `use` brings into scope, by the path it imports.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::imports::interface::Imports as _;
use crate::domain::imports::service::ImportsService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{child, end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService, Rows,
    StaticImport, StaticImportRow,
};

/// The reader implementing the `static_import` relation's rows.
pub(crate) struct StaticImportItem;

impl RustFill for StaticImportItem {
    type Relation = StaticImport;

    ryo_language::fills! {
        method StaticImportItem;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary,
            rows: &mut impl Rows<StaticImportRow>,
        ) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let use_kind = kind_bits(Kind::Node(Node::Use));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != use_kind {
                    continue;
                }
                let Some(use_tree) = child(&tree, at, Kind::Node(Node::UseTree)) else {
                    continue;
                };
                for leaf in ImportsService.leaves(&tree, use_tree) {
                    let Some(import) = ImportsService.import_of(&tree, symbols, leaf) else {
                        continue;
                    };
                    let owner = ScopesService.owner(&tree, at);
                    rows.write(StaticImportRow {
                        occurrence: CellsService.node_id(tree.file, leaf),
                        owner: FileViewService.cell(owner, symbols, tree.source, words),
                        binding: FileViewService.cell(import.binding, symbols, tree.source, words),
                        target: FileViewService.cell(import.target, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, leaf),
                            end: end(&tree, leaf),
                        },
                    });
                }
            }
        }
    }
}
