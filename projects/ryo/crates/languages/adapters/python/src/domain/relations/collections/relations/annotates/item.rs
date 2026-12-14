//! The `annotates` relation of the language: the type of each annotated parameter, the result of each annotated function and the
//! type of each annotated assignment target, as written; a quoted annotation is its text with the quotes.

use crate::domain::node::interface::{ExpressionChildren as _, NodeServicePort as _};
use crate::domain::node::service::NodeService;
use crate::domain::nodes::types::Node;

use crate::domain::model_view::types::PythonWalk;
use crate::domain::syntax::types::Kind;

use crate::domain::node::types::Numbered;

/// Reads the `annotates` rows of one Python file from its syntax tree.
pub(crate) struct AnnotatesItem<I>(core::marker::PhantomData<I>);

// The engine fills `annotates` from the walked file: every annotated parameter, function and assignment, once.
ryo_language::fills! {
    AnnotatesItem<I> => ryo_language::Annotates, walk(PythonWalk<I>) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::Annotates as ryo_language::RelationsItem>::Row;
        let children = NodeService.children(kit);
        for kind in [Node::Arg, Node::FunctionDef, Node::AsyncFunctionDef, Node::AnnAssign] {
            for Numbered { id, .. } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                let mut expressions = children.expressions_of(&file.syntax, id);
                let (target, annotation) = if kind == Node::AnnAssign {
                    let (Some(target), Some(annotation)) = (expressions.next(), expressions.next()) else {
                        continue;
                    };
                    (target, annotation)
                } else {
                    let Some(annotation) = expressions.next() else {
                        continue;
                    };
                    (id, annotation)
                };
                let span = NodeService.span_at(&file.syntax, annotation);
                rows.write(Row {
                    occurrence: NodeService.node_cell(&file.syntax, annotation),
                    owner: NodeService.node_cell(&file.syntax, target),
                    annotation: NodeService.word(words, NodeService.text_between(&file.syntax, span.start, span.end)),
                    file: file.syntax.file,
                    span,
                });
            }
        }
    }
}
