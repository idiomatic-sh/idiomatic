//! Build typed operator calls and reject unconsumed arguments.

use crate::arguments::types::{LoweredArgs, OperatorSpelling};
use crate::lower::errors::PlanLoweringError;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorLookup;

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
        arguments: LoweredArgs,
        written_inputs: StepInputs,
    ) -> Result<OperatorCall, PlanLoweringError>;
}
