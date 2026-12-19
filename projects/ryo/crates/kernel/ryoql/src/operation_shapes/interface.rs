//! Collect all operators used by `program` in first-use order.
use crate::program::types::WrittenProgram;
use ryo_operators::operator_catalog::types::OperatorName;

/// Collect all operators used by `program` in first-use order.
pub trait OperationShapesServicePort: Send + Sync {
    /// Collect all operators used by `program` in first-use order.
    fn operators_used(&self, program: &WrittenProgram) -> Vec<OperatorName>;
}
