//! Demand one relation without transferring worker ownership.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::Demand;
use crate::steps::types::RelationInput;

/// A provider bound to the current dictionary and table writer for the duration of one fill.
pub trait RelationFillServicePort {
    /// Populate the requested rows or return the provider's original fault.
    ///
    /// # Errors
    /// Returns the refusal when the requested facts are unavailable.
    fn fill(self, relation: RelationInput, demand: &Demand) -> Result<(), OperatorFault>;
}
