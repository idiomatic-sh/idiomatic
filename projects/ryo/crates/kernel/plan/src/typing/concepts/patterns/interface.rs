//! Typing for regex-backed source occurrence (`source-matches`) and text replacement (`replace`) calls.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::{Call, StepName};

/// Validate patterns and infer the columns produced by matching and replacement.
pub(crate) trait PatternsServicePort {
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
