//! The `assigns` relation of the language: the string literal a single-name `let` binds, linked to the binding and the literal.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    Assigns, AssignsRow, ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _,
    ElementReadsService, Rows,
};

/// The reader implementing the `assigns` relation's rows.
pub(crate) struct AssignsItem;

impl RustFill for AssignsItem {
    type Relation = Assigns;

    ryo_language::fills! {
        method AssignsItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<AssignsRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let let_kind = kind_bits(Kind::Node(Node::LetStmt));
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if ElementReadsService.kind_at(tree.elements, at) != let_kind {
                    continue;
                }
                let Some(name) = BindingsService.bound_name(&tree, at) else {
                    continue;
                };
                let Some(literal) = BindingsService.assigned_string(&tree, at) else {
                    continue;
                };
                rows.write(AssignsRow {
                    occurrence: CellsService.node_id(tree.file, literal),
                    binding: CellsService.node_id(tree.file, name),
                    value: CellsService.node_id(tree.file, literal),
                    owner: FileViewService.cell(
                        ScopesService.owner(&tree, at),
                        symbols,
                        tree.source,
                        words,
                    ),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, literal),
                        end: end(&tree, literal),
                    },
                });
            }
        }
    }
}
