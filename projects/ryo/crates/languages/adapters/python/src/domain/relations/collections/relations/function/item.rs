//! The `function` relation of the language: every `def`, async or not, at any depth, methods included; a lambda is no function.

use crate::types::IndexedFile;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;

/// Reads the `function` rows of one Python file from its syntax tree.
pub(super) struct FunctionItem<I, G, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected nodes.
    nodes: G,
}

impl<Voc: crate::domain::model_names::interface::NameBatchServicePort, I, G>
    FunctionItem<I, G, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I,
    G: crate::domain::node::interface::NodeServicePort,
> FunctionItem<I, G, Voc>
{
    /// The row of the function definition `node` at `id`; none for any other node and for a definition the parser gave no name.
    fn function_row(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary,
        Numbered { id, node }: Numbered<'_>,
    ) -> Option<ryo_language::FunctionRow> {
        let AnyNodeRef::StmtFunctionDef(function) = node else {
            return None;
        };
        (!function.name.id.is_empty()).then(|| ryo_language::FunctionRow {
            id: self.nodes.node_cell(file, id),
            name: self.spelling.word(
                words,
                ryo_language::NameText::from(function.name.id.as_str()),
            ),
            file: file.file,
            span: self.nodes.span_at(file, id),
        })
    }
}

// The engine fills `function` from the walked file: every row of the file, or the row of one definition, read from its node.
impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
> ryo_language::FillItem for FunctionItem<I, G, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Function;

    ryo_language::fills! {
        method FunctionItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            for kind in [Node::FunctionDef, Node::AsyncFunctionDef] {
                for numbered in self.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                    if let Some(row) = self.function_row(&file.syntax, words, numbered) {
                        rows.write(row);
                    }
                }
            }
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: ryo_language::Instruments,
    G: crate::domain::node::interface::NodeServicePort,
> ryo_language::KeyedFillItem for FunctionItem<I, G, Voc>
{
    ryo_language::fills! {
        method FunctionItem, self, kit = &self.instruments;
        keys(ryo_language::Function);
        key(ryo_language::Column::Function(ryo_language::FunctionColumn::Id)) |file, words, key, rows| {
            let found = self.nodes.keyed_node(&file.syntax, key)
                .and_then(|id| self.nodes.node_at(&file.syntax, id).map(|node| Numbered { id, node }))
                .and_then(|numbered| self.function_row(&file.syntax, words, numbered));
            if let Some(row) = found {
                rows.write(row);
            }
        }
    }
}
