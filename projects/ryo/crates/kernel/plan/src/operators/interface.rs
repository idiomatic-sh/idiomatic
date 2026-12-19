//! Build typed operator calls and reject unconsumed arguments.

use crate::arguments::types::{LoweredArg, OperatorSpelling};
use crate::lower::errors::PlanLoweringError;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorLookup;
use ryo_operators::steps::types::StepNumber;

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
