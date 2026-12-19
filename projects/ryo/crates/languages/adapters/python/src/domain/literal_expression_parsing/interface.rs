//! The `literal_expression_parsing` concept's interface.
use super::types::LiteralAnswer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::Instruments;
use ryo_language::LiteralExpressionParseRow;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use ryo_language::TokenText;

/// Stream the requested facts in syntax order.
pub(crate) trait LiteralExpressionParsingServicePort {
    /// Resolve the decoded spelling of a parser token.
    fn decoded<'f>(&self, columns: &'f FileColumns, at: Position) -> TokenText<'f>;
    /// Node coordinates shared with the traversing reader.
    type Nodes: NodeServicePort;

    /// Recorder shared across requests.
    type Recorder: Instruments;
    /// Retain the selected kit on the projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind the chosen row destination for one projection.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)>
        + LiteralExpressionParsingProjectionServicePort<Out>
    where
        Self: 'a,
        Out: 'a;
}
/// Write directly to the bound destination.
pub(crate) trait LiteralExpressionParsingProjectionServicePort<Out> {
    /// Emit the complete result of one file request.
    fn parse_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
    ) where
        Out: Rows<LiteralExpressionParseRow>;
}
