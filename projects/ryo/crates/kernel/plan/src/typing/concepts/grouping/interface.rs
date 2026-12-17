//! Typing for grouping, ordering, semantic rendering, and span projection calls.

use crate::typing::errors::TypingError;
use crate::typing::types::{OpName, TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Infer types for grouping, ordering, rendering and span operators.
pub trait GroupingServicePort {
    /// Type `span-bounds`.
    fn type_span_bounds(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `group-count`, `group-digest`, `group-min`, `group-max`, `group-ordinal`, and `order`.
    fn type_group_or_order(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `render-syntax`.
    fn type_render_syntax(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `fits-rendered`.
    fn type_fits_rendered(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `span-between`.
    fn type_span_between(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
