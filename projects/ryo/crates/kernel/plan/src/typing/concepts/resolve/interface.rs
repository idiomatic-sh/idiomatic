//! Source resolution for select expressions.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::QuerySource;

/// Resolve a select source to its typed schema.
pub(crate) trait ResolveServicePort {
    /// Resolve a [`QuerySource`] into a [`TypedStep`].
    fn resolve_source(
        &self,
        state: &TypingState<'_>,
        source: &QuerySource,
    ) -> Result<TypedStep, TypingError>;
}
