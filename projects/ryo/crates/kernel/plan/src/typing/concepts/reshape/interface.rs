//! Typing for table reshaping operators.

use crate::typing::errors::TypingError;
use crate::typing::types::{OpName, TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Derive the output schema for a table reshaping call.
pub trait ReshapeServicePort {
    /// Type `project`, `extend`, `rows`, `rank`, `words`, `prefixes`, `capture`, `subtree-class`.
    ///
    /// # Errors
    /// Returns a refusal when the operation cannot construct an output from the supplied arguments.
    fn type_reshape(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
