//! The `literal_expression_parsing` concept's interface.

use super::types::LiteralParseOutcome;
use ryo_language::NameText;

/// The `literal_expression_parsing` concept interface.
pub(crate) trait LiteralExpressionParsing {
    /// Translate an application-owned outcome into the stable relation vocabulary.
    fn outcome_name(&self, outcome: LiteralParseOutcome) -> NameText<'static>;
}
