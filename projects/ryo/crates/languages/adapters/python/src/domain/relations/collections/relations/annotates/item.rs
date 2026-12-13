//! The `annotates` relation of the language: the type of each annotated parameter, the result of each annotated function and the
//! type of each annotated assignment target, as written; a quoted annotation is its text with the quotes.

use crate::domain::node_categories::interface::NodeCategories as _;
use crate::domain::node_projection::interface::{NodeRows as _, NodeWords as _};
use crate::domain::nodes::types::Node;

use crate::domain::relations::types::PythonFile;
use crate::domain::syntax::types::Kind;

use crate::domain::node_projection::types::Numbered;

/// Reads the `annotates` rows of one Python file from its syntax tree.
pub(crate) struct AnnotatesItem<I>(core::marker::PhantomData<I>);

// The engine fills `annotates` from the walked file: every annotated parameter, function and assignment, once.
ryo_language::fills! {
    AnnotatesItem<I> => ryo_language::Annotates, file('f, PythonFile<'f, I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Annotates as ryo_language::RelationsItem>::Row;
        let children = file.children;
        for kind in [Node::Arg, Node::FunctionDef, Node::AsyncFunctionDef, Node::AnnAssign] {
            for Numbered { id, .. } in file.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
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
                let span = file.nodes.span_at(&file.syntax, annotation);
                rows.write(Row {
                    occurrence: file.nodes.node_cell(&file.syntax, annotation),
                    owner: file.nodes.node_cell(&file.syntax, target),
                    annotation: file.nodes.word(words, file.nodes.text_between(&file.syntax, span.start, span.end)),
                    file: file.syntax.file,
                    span,
                });
            }
        }
    }
}
