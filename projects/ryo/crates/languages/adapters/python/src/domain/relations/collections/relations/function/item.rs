//! The `function` relation of the language: every `def`, async or not, at any depth, methods included; a lambda is no function.

use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::types::IndexedFile;

use crate::domain::node::types::{Numbered, SyntaxFile};
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::AnyNodeRef;

/// Reads the `function` rows of one Python file from its syntax tree.
pub(crate) struct FunctionItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FunctionItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// The row of the function definition `node` at `id`; none for any other node and for a definition the parser gave no name.
fn function_row(
    file: &SyntaxFile<'_, impl ryo_language::Instruments>,
    words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    Numbered { id, node }: Numbered<'_>,
) -> Option<ryo_language::FunctionRow> {
    let AnyNodeRef::StmtFunctionDef(function) = node else {
        return None;
    };
    (!function.name.id.is_empty()).then(|| ryo_language::FunctionRow {
        id: NodeService.node_cell(file, id),
        name: NodeService.word(
            words,
            ryo_language::NameText::from(function.name.id.as_str()),
        ),
        file: file.file,
        span: NodeService.span_at(file, id),
    })
}

// The engine fills `function` from the walked file: every row of the file, or the row of one definition, read from its node.
ryo_language::fills! {
    FunctionItem<I> => ryo_language::Function, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        for kind in [Node::FunctionDef, Node::AsyncFunctionDef] {
            for numbered in NodeService.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                if let Some(row) = function_row(&file.syntax, words, numbered) {
                    rows.write(row);
                }
            }
        }
    }
    key(ryo_language::Column::Function(ryo_language::FunctionColumn::Id)) |file, words, key, rows| {
        let found = NodeService.keyed_node(&file.syntax, key)
            .and_then(|id| NodeService.node_at(&file.syntax, id).map(|node| Numbered { id, node }))
            .and_then(|numbered| function_row(&file.syntax, words, numbered));
        if let Some(row) = found {
            rows.write(row);
        }
    }
}
