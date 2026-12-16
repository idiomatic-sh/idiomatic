//! Dispatch for two-source selections.
use super::schema::{BandHandled, BandRequest};
use crate::operator_catalog::errors::OperatorFault;

/// Pair operations borrow the same readers, evaluator and sink.
pub trait BandPathsServicePort {
    /// Attempt the ordered band path. An unsupported band leaves the sink untouched.
    ///
    /// # Errors
    /// Returns the first evaluation or publication error.
    fn sorted(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault>;
    /// Run the pushed equijoin or product on an available pair.
    ///
    /// # Errors
    /// Returns the first evaluation or publication error.
    fn pushed(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault>;
}

/// Evaluate a selection on the two readers bound for this operation.
pub trait BandServicePort {
    /// Execute the chosen strategy or return control to the general scan.
    ///
    /// # Errors
    /// Propagates evaluation and publication errors without retrying another path.
    fn run_pair(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault>;
}
