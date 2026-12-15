//! Run ordinary and restricted antijoin probes.
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinContext;
use crate::operator_catalog::errors::OperatorFault;

/// Run ordinary and restricted antijoin probes.
pub(crate) trait AntijoinKernelServicePort {
    /// Bound arguments supplied for this item.
    type Arguments;
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin(
        &mut self,
        arguments: &Self::Arguments,
        shapes: crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes<
            '_,
        >,
        ctx: AntijoinContext<'_>,
    ) -> Result<(), OperatorFault>;
}
