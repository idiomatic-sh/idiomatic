//! Typing for `select`, two-source `join`, and fragment relation contracts.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::program::types::FragmentContract;
use ryo_ryoql::query_syntax::types::Select;
use ryo_ryoql::query_tokens::types::StepName;

/// Validate selects and the schemas at fragment boundaries.
pub trait SelectServicePort {
    /// Type a `Select` expression (single source or 2-way `Join`).
    ///
    /// # Errors
    /// Returns a refusal when a source, column or condition cannot be typed.
    fn type_select(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        select: &Select,
    ) -> Result<TypedStep, TypingError>;

    /// Check fragment input contracts before a fragment's first expanded step.
    ///
    /// # Errors
    /// Returns a refusal when an input violates its declared fragment schema.
    fn check_fragment_inputs(
        &self,
        state: &TypingState<'_>,
        contract: &FragmentContract,
    ) -> Result<(), TypingError>;

    /// Check fragment output contract after the fragment's result step.
    ///
    /// # Errors
    /// Returns a refusal when the returned step violates the declared result schema.
    fn check_fragment_output(
        &self,
        state: &TypingState<'_>,
        contract: &FragmentContract,
    ) -> Result<(), TypingError>;
}
