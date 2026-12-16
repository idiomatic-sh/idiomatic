//! The `band_paths` contract.

use crate::kernels::concepts::band::schema::{BandHandled, BandRequest};
use crate::operator_catalog::errors::OperatorFault;

/// Evaluate and publish pairs through the same exclusive worker loans.
///
/// Each call starts a new scan. On error the caller must discard any rows
/// already written by that attempt before retrying the request.
pub trait BandPathsServicePort {
    /// Try the ordered band path. An unsupported band leaves the sink untouched.
    ///
    /// # Errors
    /// Returns the first evaluation or publication error.
    fn sorted(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault>;

    /// Run the pushed equijoin or product when both readers are available.
    ///
    /// # Errors
    /// Returns the first evaluation or publication error.
    fn pushed(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault>;
}
