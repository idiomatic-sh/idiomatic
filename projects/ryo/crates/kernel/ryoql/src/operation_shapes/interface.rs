//! Collect all operators used by `program` in first-use order.
use super::types::OperatorsUsed;
use crate::program::types::WrittenProgram;

/// Collect all operators used by `program` in first-use order.
pub trait OperationShapesServicePort: Send + Sync {
    /// Collect all operators used by `program` in first-use order.
    fn operators_used(&self, program: &WrittenProgram) -> OperatorsUsed;
}
