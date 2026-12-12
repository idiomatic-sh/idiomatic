//! The `static_call` relation of the language: a call whose callee is a path written out, or a method called by name.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService, Rows,
    StaticCall, StaticCallRow,
};

/// The reader implementing the `static_call` relation's rows.
pub(crate) struct StaticCallItem;

impl RustFill for StaticCallItem {
    type Relation = StaticCall;

    ryo_language::fills! {
        method StaticCallItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<StaticCallRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::CallExpr)),
                kind_bits(Kind::Node(Node::MethodCallExpr)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                let Some(call) = ReferencesService.called(&tree, symbols, at) else {
                    continue;
                };
                let owner = ScopesService.owner(&tree, at);
                rows.write(StaticCallRow {
                    occurrence: CellsService.node_id(tree.file, call.callee),
                    owner: FileViewService.cell(owner, symbols, tree.source, words),
                    target: FileViewService.cell(call.target, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: start(&tree, call.callee),
                        end: end(&tree, call.callee),
                    },
                });
            }
        }
    }
}
