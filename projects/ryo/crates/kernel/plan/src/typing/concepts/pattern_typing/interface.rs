//! Typing for regex-backed source occurrence (`source-matches`) and text replacement (`replace`) calls.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Validate patterns and infer the columns produced by matching and replacement.
pub trait PatternTypingServicePort {
    /// Type `replace`, validating literal regex syntax.
    ///
    /// # Errors
    /// Returns a refusal when the input, pattern or replacement is invalid.
    fn type_replace(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `source-matches`, validating literal regex syntax and named captures via HIR.
    ///
    /// # Errors
    /// Returns a refusal when the source scope, span or capture arguments are invalid.
    fn type_source_matches(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
