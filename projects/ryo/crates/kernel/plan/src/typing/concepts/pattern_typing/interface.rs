//! Typing for regex-backed source occurrence (`source-matches`) and text replacement (`replace`) calls.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Validate patterns and infer the columns produced by matching and replacement.
pub trait PatternTypingServicePort {
    /// Type `replace`, validating literal regex syntax.
    fn type_replace(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `source-matches`, validating literal regex syntax and named captures via HIR.
    fn type_source_matches(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
