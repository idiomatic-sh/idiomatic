//! Call operator dispatch plus set operations, `antijoin`, `as-of`, `ordered-match`, and `join`.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::{Call, StepName};

/// Dispatch operator calls and report their output columns.
pub(crate) trait CallsServicePort {
    /// Type an operator [`Call`] statement.
    fn type_call(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
