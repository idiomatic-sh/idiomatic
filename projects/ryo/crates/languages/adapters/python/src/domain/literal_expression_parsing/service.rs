//! Reconstruct preserved logical string carriers and cache only syntactic outcomes.
use super::constants;
use super::interface::LiteralExpressionParsing;
use super::types::LiteralParseOutcome;

use ryo_language::NameText;

/// Missing logical carriers must remain observable through a partial relation read.
pub(crate) const INCOMPLETE: &str = constants::INCOMPLETE;

/// The `literal_expression_parsing` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LiteralExpressionParsingService;

impl LiteralExpressionParsing for LiteralExpressionParsingService {
    fn outcome_name(&self, outcome: LiteralParseOutcome) -> NameText<'static> {
        match outcome {
            LiteralParseOutcome::Parsed => NameText::from(constants::PARSED),
            LiteralParseOutcome::Malformed => NameText::from(constants::MALFORMED),
            LiteralParseOutcome::Unavailable => NameText::from(constants::UNAVAILABLE),
        }
    }
}
