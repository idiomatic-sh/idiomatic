//! The `annotates` relation of the language: the type of each annotated parameter, the result of each annotated function and the
//! type of each annotated assignment target, as written; a quoted annotation is its text with the quotes.

use crate::domain::node::interface::ExpressionChildren as _;

use crate::domain::nodes::types::Node;

use crate::domain::model_view::types::PythonWalk;
use crate::domain::syntax::types::Kind;

use crate::domain::node::types::Numbered;

/// Reads the `annotates` rows of one Python file from its syntax tree.
pub(crate) struct AnnotatesItem<I, G> {
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
}

impl<I, G> AnnotatesItem<I, G> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I, nodes: G) -> Self {
        Self { instruments, nodes }
    }
}

impl<I: ryo_language::Instruments, G: crate::domain::node::interface::NodeServicePort>
    crate::domain::model_view::interface::PythonFill<I> for AnnotatesItem<I, G>
{
    type Relation = ryo_language::Annotates;
    ryo_language::fills! {
        bound AnnotatesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut <PythonWalk<I> as ryo_language::Fillers>::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::AnnotatesRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Annotates as ryo_language::RelationsItem>::Row;
            let children = self.nodes.children(kit);
            for kind in [Node::Arg, Node::FunctionDef, Node::AsyncFunctionDef, Node::AnnAssign] {
                for Numbered { id, .. } in self.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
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
                    let span = self.nodes.span_at(&file.syntax, annotation);
                    rows.write(Row {
                        occurrence: self.nodes.node_cell(&file.syntax, annotation),
                        owner: self.nodes.node_cell(&file.syntax, target),
                        annotation: self.nodes.word(words, self.nodes.text_between(&file.syntax, span.start, span.end)),
                        file: file.syntax.file,
                        span,
                    });
                }
            }
        }
    }
}
