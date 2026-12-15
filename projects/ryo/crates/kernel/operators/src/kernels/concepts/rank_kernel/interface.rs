//! Execute the bound rank operation.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

/// Publish rows with a known spelling and append their first matching rank.
pub(crate) trait RankKernelServicePort {
    /// Authored operands specific to this physical operator.
    type Arguments;
    /// Publish rows with a known spelling and append their first matching rank.
    fn rank(
        &mut self,
        arguments: &Self::Arguments,
        ranks: &Result<
            crate::operator_catalog::collections::operators::rank::types::RankLayers,
            OperatorFault,
        >,
        shape: &Shape,
    ) -> Result<(), OperatorFault>;
}
