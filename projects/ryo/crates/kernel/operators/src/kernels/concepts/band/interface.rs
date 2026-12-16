//! Dispatch for two-source selections.
use super::schema::{BandHandled, BandRequest};
use crate::operator_catalog::errors::OperatorFault;

/// Evaluate a selection on the two readers bound for this operation.
pub trait BandServicePort {
    /// Execute the chosen strategy or return control to the general scan.
    ///
    /// # Errors
    /// Propagates evaluation and publication errors without retrying another path.
    fn run_pair(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault>;
}
