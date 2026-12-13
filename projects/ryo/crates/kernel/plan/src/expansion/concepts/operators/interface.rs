//! Build typed operator calls and reject unconsumed arguments.

use crate::expansion::concepts::state::types::{LoweredArg, OperatorSpelling};
use crate::lower::types::PlanLoweringError;
use ryo_operators::{OperatorCall, OperatorLookup, StepNumber};

/// Build typed operator calls and reject unconsumed arguments.
pub trait OperatorsServicePort: Send + Sync {
    /// Build the typed [`OperatorCall`] for one operator call, rejecting missing/extra/malformed arguments.
    ///
    /// # Errors
    ///
    /// Returns the operator and argument that failed validation.
    fn build_operator_call(
        &self,
        lookup: OperatorLookup,
        operator: OperatorSpelling<'_>,
        arguments: Vec<LoweredArg>,
        written_inputs: Vec<StepNumber>,
    ) -> Result<OperatorCall, PlanLoweringError>;
}
