//! Read decoded literal elements from f-strings.

use crate::domain::literal_facts::interface::LiteralFacts as _;
use crate::domain::literal_facts::service::LiteralFactsService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;

use crate::domain::node::types::Numbered;
use crate::domain::nodes::types::Node as TypedNode;
use crate::domain::syntax::types::Kind as TypedKind;

/// The optional decoded f-string literal reader.
pub(crate) struct InterpolatedStringLiteralItem;

// The engine fills `interpolated-string-literal` from the walked file: every row of the file, once.
ryo_language::fills! {
    InterpolatedStringLiteralItem => ryo_language::InterpolatedStringLiteral, walk(PythonWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::InterpolatedStringLiteral as ryo_language::RelationsItem>::Row;
        let mut pieces = Vec::new();
        for Numbered { id, node } in NodeService.nodes_of_kind(&file.syntax, TypedKind::Node(TypedNode::JoinedStr)) {
            pieces.clear();
            LiteralFactsService.fragments(node, &mut pieces);
            for piece in &pieces {
                rows.write(Row {
                    id: NodeService.node_cell(&file.syntax, piece.id),
                    owner: NodeService.node_cell(&file.syntax, id),
                    value: NodeService.word(words, piece.value),
                    file: file.syntax.file,
                    span: NodeService.span_at(&file.syntax, piece.id),
                });
            }
        }
    }
}
