//! Typing for `select`, two-source `join`, and fragment relation contracts.

use crate::typing::errors::TypingError;
use crate::typing::types::{TypedStep, TypingState};
use ryo_ryoql::{FragmentContract, Select, StepName};

/// Validate selects and the schemas at fragment boundaries.
pub(crate) trait SelectServicePort {
    /// Type a `Select` expression (single source or 2-way `Join`).
    fn type_select(
        &self,
        state: &TypingState<'_>,
        name: &StepName,
        select: &Select,
    ) -> Result<TypedStep, TypingError>;

    /// Check fragment input contracts before a fragment's first expanded step.
    fn check_fragment_inputs(
        &self,
        state: &TypingState<'_>,
        contract: &FragmentContract,
    ) -> Result<(), TypingError>;

    /// Check fragment output contract after the fragment's result step.
    fn check_fragment_output(
        &self,
        state: &TypingState<'_>,
        contract: &FragmentContract,
    ) -> Result<(), TypingError>;
}
