//! The `annotates` relation of the language: the type of each annotated parameter, the result of each annotated function and the
//! type of each annotated assignment target, as written; a quoted annotation is its text with the quotes.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ryo_language::Annotates;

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

impl<Voc: NameBatchServicePort, I, G, C> AnnotatesItem<I, G, C, Voc> {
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

ryo_language::fills! {
    AnnotatesItem<I, G: NodeServicePort, C: NodeCategoriesServicePort, Voc: NameBatchServicePort> => Annotates, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <Annotates as ryo_language::RelationsItem>::Row;
            let children = &owner.children;
            for kind in [Node::Arg, Node::FunctionDef, Node::AsyncFunctionDef, Node::AnnAssign] {
                for Numbered { id, .. } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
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
                    let span = owner.nodes.span_at(&file.syntax, annotation);
                    rows.write(Row {
                        occurrence: owner.nodes.node_cell(&file.syntax, annotation),
                        owner: owner.nodes.node_cell(&file.syntax, target),
                        annotation: owner.spelling.word(words, owner.nodes.text_between(&file.syntax, span.start, span.end)),
                        file: file.syntax.file,
                        span,
                    });
                }
            }
        }
}
