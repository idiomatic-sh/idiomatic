//! The `literal_expression_parsing` concept's interface.
use super::types::LiteralAnswer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::{Dictionary, FileColumns, LiteralExpressionParseRow, Position, Rows, TokenText};

/// Stream the requested facts in syntax order.
pub(crate) trait LiteralExpressionParsingServicePort {
    /// Resolve the decoded spelling of a parser token.
    fn decoded<'f>(&self, columns: &'f FileColumns, at: Position) -> TokenText<'f>;
    /// Node coordinates shared with the traversing reader.
    type Nodes: NodeServicePort;

    /// Emit the complete result of one file request.
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl Rows<LiteralExpressionParseRow>,
    );
}
