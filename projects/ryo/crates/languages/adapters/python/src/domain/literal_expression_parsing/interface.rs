//! The `literal_expression_parsing` concept's interface.

use super::types::LiteralAnswer;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;

/// Stream the requested facts in syntax order.
pub(crate) trait LiteralExpressionParsingServicePort {
    /// Resolve the decoded spelling of a parser token.
    fn decoded<'f>(
        &self,
        columns: &'f ryo_language::FileColumns,
        at: ryo_language::Position,
    ) -> ryo_language::TokenText<'f>;
    /// Node coordinates shared with the traversing reader.
    type Nodes: crate::domain::node::interface::NodeServicePort;

    /// Emit the complete result of one file request.
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut ryo_language::Dictionary,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralExpressionParseRow>,
    );
}
