//! Emit optional primitive-literal properties from parser-owned payloads.

use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use ryo_language::TreeRead as _;

use crate::domain::nodes::types::Node as TypedNode;
use crate::domain::syntax::{service::kind_bits, types::Kind};

/// The optional Python primitive-literal reader.
pub(crate) struct LiteralPropertiesItem<I>(core::marker::PhantomData<I>);

// The engine fills `literal-properties` from the walked file: every row of the file, once.
ryo_language::fills! {
    LiteralPropertiesItem<I> => ryo_language::LiteralProperties, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::LiteralProperties as ryo_language::RelationsItem>::Row;
        let memo = &mut file.model.words.get_mut().fixed;
        let tree = file.syntax.tree;
        let kind = kind_bits(Kind::Node(TypedNode::Constant));
        for &id in (file.syntax.table).ids_of_kind(kind) {
            let Some(place) = NodeService.place_of_id(tree, id) else { continue };
            if let Some(node) = tree.nodes.get(usize::from(NodeService.index_of(place)))
                && let Some(found) = LiteralFactsService.properties(*node)
            {
                rows.write(Row {
                    id: NodeService.node_cell(&file.syntax, id),
                    kind: ModelNamesService.fixed_word(words, memo, found.kind),
                    zero: found.zero,
                    empty: found.empty,
                    boolean: found.boolean,
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
    }
}
