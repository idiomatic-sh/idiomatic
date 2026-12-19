//! Consume later rows once per key in order.
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Consume later rows once per key in order.
pub(crate) trait OrderedMatchKernelServicePort {
    /// Authored operands of this ordered pair.
    type Arguments;
    /// Consume later rows once per key in order.
    fn write_ordered_match(
        &mut self,
        arguments: &Self::Arguments,
        left_shape: &Shape,
        right_shape: &Shape,
        dictionary: &Dictionary,
    ) -> Result<(), OperatorFault>;
}
