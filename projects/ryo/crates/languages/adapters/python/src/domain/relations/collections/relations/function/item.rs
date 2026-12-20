//! The `function` relation of the language: every `def`, async or not, at any depth, methods included; a lambda is no function.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;
use ryo_language::Function;
use ryo_language::FunctionRow;
use ryo_language::NameText;

/// Reads the `function` rows of one Python file from its syntax tree.
pub(super) struct FunctionItem<I, G, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected nodes.
    nodes: G,
}

impl<I, G, Voc> FunctionItem<I, G, Voc> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
        }
    }
}

// The engine fills `function` from the walked file: every row of the file, or the row of one definition, read from its node.
ryo_language::fills! {
    FunctionItem<I, G: NodeServicePort, Voc: NameBatchServicePort> => Function, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            for kind in [Node::FunctionDef, Node::AsyncFunctionDef] {
                for Numbered { id, node } in owner.nodes.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                    if let AnyNodeRef::StmtFunctionDef(function) = node
                        && !function.name.id.is_empty()
                    {
                        rows.write(FunctionRow {
                            id: owner.nodes.node_cell(&file.syntax, id),
                            name: owner
                                .spelling
                                .word(words, NameText::from(function.name.id.as_str())),
                            file: file.syntax.file,
                            span: owner.nodes.span_at(&file.syntax, id),
                        });
                    }
                }
            }
        }
        key(ryo_language::Column::Function(ryo_language::FunctionColumn::Id)) |file, words, key, rows, owner| {
            let found = Option::from(owner.nodes.keyed_node(&file.syntax, key))
                .and_then(|id| Option::from(owner.nodes.node_at(&file.syntax, id)).map(|node| Numbered { id, node }));
            if let Some(Numbered {
                id,
                node: AnyNodeRef::StmtFunctionDef(function),
            }) = found
                && !function.name.id.is_empty()
            {
                rows.write(FunctionRow {
                    id: owner.nodes.node_cell(&file.syntax, id),
                    name: owner
                        .spelling
                        .word(words, NameText::from(function.name.id.as_str())),
                    file: file.syntax.file,
                    span: owner.nodes.span_at(&file.syntax, id),
                });
            }
        }
}
