//! The `annotates` relation of the language: the type of each annotated parameter, the result of each annotated function and the
//! type of each annotated assignment target, as written; a quoted annotation is its text with the quotes.

use crate::domain::node_categories::interface::NodeCategoriesServicePort;

use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use crate::types::IndexedFile;

use crate::domain::node::types::Numbered;

/// Reads the `annotates` rows of one Python file from its syntax tree.
pub(super) struct AnnotatesItem<I, G, C, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Worker node reader.
    nodes: G,
    /// Expression selection bound to this worker.
    children: C,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G, C>
    AnnotatesItem<I, G, C, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G, children: C) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
            children,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
    C: NodeCategoriesServicePort,
> ryo_language::FillItem for AnnotatesItem<I, G, C, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Annotates;
    ryo_language::fills! {
        method AnnotatesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::AnnotatesRow>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Annotates as ryo_language::RelationsItem>::Row;
            let children = &self.children;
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
                        annotation: self.spelling.word(words, self.nodes.text_between(&file.syntax, span.start, span.end)),
                        file: file.syntax.file,
                        span,
                    });
                }
            }
        }
    }
}
