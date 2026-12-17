//! Typing for grouping, ordering, semantic rendering, and span projection calls.

use crate::typing::errors::TypingError;
use crate::typing::types::{OpName, TypedStep, TypingState};
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_tokens::types::StepName;

/// Infer types for grouping, ordering, rendering and span operators.
pub trait GroupingServicePort {
    /// Type `span-bounds`.
    ///
    /// # Errors
    /// Returns a refusal when the specified span or output columns are invalid.
    fn type_span_bounds(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `group-count`, `group-digest`, `group-min`, `group-max`, `group-ordinal`, and `order`.
    ///
    /// # Errors
    /// Returns a refusal when a group key, order column or output name is invalid.
    fn type_group_or_order(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        op: OpName<'_>,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `render-syntax`.
    ///
    /// # Errors
    /// Returns a refusal when the syntax arguments or rendering context are invalid.
    fn type_render_syntax(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `fits-rendered`.
    ///
    /// # Errors
    /// Returns a refusal when a rendered value or its width constraint is invalid.
    fn type_fits_rendered(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;

    /// Type `span-between`.
    ///
    /// # Errors
    /// Returns a refusal when the span endpoints are missing or incompatible.
    fn type_span_between(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        call: &Call,
    ) -> Result<TypedStep, TypingError>;
}
