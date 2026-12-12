//! Optional decoded bytes; source spelling is never parsed by this reader.

use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_view::interface::ModelView as _;
use crate::domain::model_view::service::ModelViewService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::model_view::types::ModelPart;

use crate::domain::node::types::Numbered;
use crate::domain::{nodes::types::Node, syntax::types::Kind};
use ryo_language::NameText;
/// Optional reader for original byte-string occurrences.
pub(crate) struct BytesLiteralItem<I>(core::marker::PhantomData<I>);

// The engine fills `bytes-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    BytesLiteralItem<I> => ryo_language::BytesLiteral, walk(PythonWalk<I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::BytesLiteral as ryo_language::RelationsItem>::Row;
        // The owner of a node is the scope the model says it is evaluated in.
        ModelViewService.built(file.model, &mut file.built, ModelPart::Lexical, file.syntax.tree);
        let owned = &file.model.lexical.scope_of;
        let hex = &mut file.buffers.text;
        for Numbered { id, node } in NodeService.nodes_of_kind(&file.syntax, Kind::Node(Node::Constant)) {
            if LiteralFactsService.bytes_hex(node, hex).is_some() {
                rows.write(Row {
                    occurrence: NodeService.node_cell(&file.syntax, id),
                    owner: NodeService.node_cell(&file.syntax, owned.get(usize::from(NodeService.index_of(id))).copied().unwrap_or(ryo_language::Position::from(0))),
                    hex_value: NodeService.word(words, NameText::from(hex.0.as_ref())),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, id),
                });
            }
        }
    }
}
