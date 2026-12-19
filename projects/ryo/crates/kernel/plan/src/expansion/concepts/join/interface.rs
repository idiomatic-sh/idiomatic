//! Pure construction of two-source `Select` calls from `join(...)` sugar arguments.
use crate::arguments::types::OperatorSpelling;
use crate::expansion::concepts::state::types::ProgramScope;
use crate::expansion::types::ExpandedFailure;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::query_syntax::types::Argument;

/// Pure construction of two-source `Select` calls from `join(...)` sugar arguments.
pub trait JoinServicePort: Send + Sync {
    /// Construct the two-source [`OperatorCall::Select`] for `join(...)` from lowered step inputs and raw arguments.
    ///
    /// # Errors
    /// Returns a refusal when the join sources, predicates or projection cannot be lowered.
    fn lower_join_select(
        &self,
        join_word: OperatorSpelling<'_>,
        left: StepNumber,
        right: StepNumber,
        arguments: &[Argument],
        scope: &ProgramScope<'_>,
    ) -> Result<OperatorCall, ExpandedFailure>;
}
