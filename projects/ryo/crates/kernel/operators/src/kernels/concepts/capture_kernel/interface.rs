//! Execute the bound capture operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Expand pattern captures on a materialized source.
pub(crate) trait CaptureKernelServicePort {
    /// Execution phase supplied by the worker.
    type Phase<'a>;
    /// Bound arguments supplied for this item.
    type Arguments;
    /// Enumerate capture slots and intern the matching spellings for this file.
    fn capture(
        &mut self,
        arguments: &Self::Arguments,
        shape: &Shape,
        phase: &Self::Phase<'_>,
    ) -> Result<(), OperatorFault>;
}
