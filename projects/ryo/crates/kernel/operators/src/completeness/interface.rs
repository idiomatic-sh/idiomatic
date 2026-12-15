//! The `completeness` contract.

use super::types::AbsenceSensitivity;
use crate::operator_catalog::{interface::OperatorCatalog, types::OperatorCall};
/// Classify the effect of an incomplete input on an operator.
pub trait CompletenessServicePort {
    /// Catalog used by the worker for both classification and operator lookup.
    type Operators: OperatorCatalog;
    /// Lend the catalog selected for this plan.
    fn operators(&self) -> &Self::Operators;
    /// Identify an input whose missing rows can invalidate the output.
    fn sensitivity_of(&self, call: &OperatorCall) -> AbsenceSensitivity;
}
