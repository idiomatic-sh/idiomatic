//! Read only demanded numeric occurrences, preserving partiality and real source IDs.

use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::Numbered;
use crate::domain::{nodes::types::Node, syntax::types::Kind};

/// Optional numeric literal reader; no projection runs until this relation is requested.
pub(crate) struct NumericLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `numeric-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    NumericLiteralItem<I> => ryo_language::NumericLiteral, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::NumericLiteral as ryo_language::RelationsItem>::Row;
        let memo = &mut file.model.words.get_mut().fixed;
        let value = &mut file.buffers.text;
        for Numbered { id, .. } in NodeService.semantic_nodes_of_kind(&file.syntax, Kind::Node(Node::Constant)) {
            if let Some(found) = LiteralFactsService.number(&file.syntax, id, value) {
                rows.write(Row {
                    id: NodeService.node_cell(&file.syntax, id),
                    kind: ModelNamesService.fixed_word(words, memo, found.kind),
                    value: NodeService.word(words, ryo_language::NameText::from(value.0.as_ref())),
                    exact_digits: found.exact,
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
    }
}
