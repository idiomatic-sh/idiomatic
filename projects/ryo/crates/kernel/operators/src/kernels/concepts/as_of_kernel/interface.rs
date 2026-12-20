//! Pair each left row with its nearest eligible peers.
use crate::operator_catalog::collections::operators::ordered_match::types::FileScope;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Pair each left row with its nearest eligible peers.
pub(crate) trait AsOfKernelServicePort {
    /// Authored operands of this ordered pair.
    type Arguments;
    /// Pair each left row with its nearest eligible peers.
    fn write_as_of(
        &mut self,
        arguments: &Self::Arguments,
        left_shape: &Shape,
        right_shape: &Shape,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault>;
}
