//! Read one terminal outcome for every visible function definition.
use super::constants::INCOMPLETE;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::terminal_facts::interface::TerminalFacts as _;
use crate::domain::terminal_facts::service::TerminalFactsService;

use crate::domain::node::types::Numbered;

use crate::domain::{nodes::types::Node, syntax::types::Kind};

/// Reads one terminal outcome for each visible function.
pub(crate) struct FunctionTerminalItem<I>(core::marker::PhantomData<I>);

// The engine fills `function-terminal` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionTerminalItem<I> => ryo_language::FunctionTerminal, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::FunctionTerminal as ryo_language::RelationsItem>::Row;
        if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
        }
        let memo = &mut file.model.words.get_mut().fixed;
        for kind in [Node::FunctionDef, Node::AsyncFunctionDef] {
            for Numbered { id, node } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(kind)) {
                let ruff_python_ast::AnyNodeRef::StmtFunctionDef(function) = node else {
                    continue;
                };
                rows.write(Row {
                    id: NodeService.node_cell(&file.syntax, id),
                    outcome: ModelNamesService.fixed_word(words, memo, TerminalFactsService.outcome(function)),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
    }
}
