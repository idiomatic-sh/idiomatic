//! The `call_argument` relation of the language: each argument of a call, by its place among the arguments as they are written.

use crate::domain::model_view::types::PythonWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use ruff_python_ast::{AnyNodeRef, ArgOrKeyword};

/// Reads the `call-argument` rows of one Python file from its syntax tree.
pub(crate) struct CallArgumentItem<I>(core::marker::PhantomData<I>);

// The engine fills `call-argument` from the walked file: every row of the file, once.
ryo_language::fills! {
    CallArgumentItem<I> => ryo_language::CallArgument, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::CallArgument as ryo_language::RelationsItem>::Row;
        for Numbered { id, node } in NodeService.semantic_nodes_of_kind(&file.syntax, Kind::Node(Node::Call)) {
            let AnyNodeRef::ExprCall(call) = node else {
                continue;
            };
            for (position, argument) in call.arguments.iter_source_order().enumerate() {
                let expression = match argument {
                    ArgOrKeyword::Arg(expression) => expression,
                    ArgOrKeyword::Keyword(keyword) => &keyword.value,
                };
                let Some(place) = NodeService.id_of(expression) else {
                    continue;
                };
                let at = NodeService.table_id(file.syntax.tree.segments, place);
                rows.write(Row {
                    call: NodeService.node_cell(&file.syntax, id),
                    position: ryo_language::Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                    expression: NodeService.node_cell(&file.syntax, at),
                    passes: NameFactsService.passed(expression)
                        .map_or(ryo_language::NO_SYMBOL, |name| NodeService.word(words, name)),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, at),
                });
            }
        }
    }
}
