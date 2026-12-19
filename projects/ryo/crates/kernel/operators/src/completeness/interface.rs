//! The completeness contract.
use super::types::AbsenceSensitivity;
use crate::operator_catalog::types::OperatorName;

/// Classify the effect of an incomplete input on an operator.
pub trait CompletenessServicePort {
    /// Identify an input whose missing rows can invalidate the output.
    fn sensitivity_of(&self, name: OperatorName) -> AbsenceSensitivity;
}
