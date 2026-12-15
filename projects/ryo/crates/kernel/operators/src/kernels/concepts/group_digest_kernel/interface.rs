//! Execute the bound group digest operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
pub(crate) trait GroupDigestKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
    fn group_digest(
        &mut self,
        shape: &Shape,
        arguments: &Self::Arguments,
        file: ryo_table::table::types::CellWord,
    ) -> Result<(), OperatorFault>;
}
