//! The `call_argument` relation of the language: each argument of a call whose callee is a path written out, or of a method called by
//! name, by its place among the arguments.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::References as _;
use crate::domain::references::service::ReferencesService;
use crate::domain::syntax::service::{end, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, CallArgument, CallArgumentRow, Cells as _, CellsService, Dictionary,
    ElementReads as _, ElementReadsService, Integer, Rows,
};

/// The reader implementing the `call_argument` relation's rows.
pub(crate) struct CallArgumentItem;

impl RustFill for CallArgumentItem {
    type Relation = CallArgument;

    ryo_language::fills! {
        method CallArgumentItem;
        fn fill(
            file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
            words: &mut Dictionary,
            rows: &mut impl Rows<CallArgumentRow>,
        ) {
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
                for (ordinal, argument) in ReferencesService.arguments_of(&tree, at).enumerate() {
                    let position = Integer::from(i64::from(u32::try_from(ordinal).unwrap_or(u32::MAX)));
                    let passed = ReferencesService.passed(&tree, argument);
                    rows.write(CallArgumentRow {
                        call: CellsService.node_id(tree.file, call.callee),
                        position,
                        expression: CellsService.node_id(tree.file, argument),
                        passes: FileViewService.cell(passed, symbols, tree.source, words),
                        file: tree.file,
                        span: ByteSpan {
                            start: start(&tree, argument),
                            end: end(&tree, argument),
                        },
                    });
                }
            }
        }
    }
}
