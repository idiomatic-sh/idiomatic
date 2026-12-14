//! The `literal_expression_parsing` concept's interface.

use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use ryo_language::NameText;

/// The `literal_expression_parsing` concept interface.
pub(crate) trait LiteralExpressionParsing {
    /// Translate an application-owned outcome into the stable relation vocabulary.
    fn outcome_name(&self, outcome: LiteralParseOutcome) -> NameText<'static>;
}

/// Stream the requested facts in syntax order.
pub(crate) trait LiteralExpressionParsingServicePort {
    /// Node coordinates shared with the traversing reader.
    type Nodes: crate::domain::node::interface::NodeServicePort;

    /// Emit the complete result of one file request.
    fn parse_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        outcomes: impl Iterator<Item = LiteralAnswer>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::LiteralExpressionParseRow>,
    );
}
