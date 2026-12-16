//! Run ordinary and restricted antijoin probes.
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort;
use crate::operator_catalog::collections::operators::antijoin::types::{
    AntijoinContext, AntijoinShapes, ProbePolicy,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;

/// Run ordinary and restricted antijoin probes.
pub(crate) trait AntijoinKernelServicePort {
    /// Bound arguments supplied for this item.
    type Arguments;
    /// Borrow aligned cursors from the selected column session for a full key or a suffix.
    type Probe<'a, L, R>: CompositeProbeServicePort + From<(&'a [L], &'a [R])>
    where
        L: ColumnRead + 'a,
        R: ColumnRead + 'a;
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin(
        &mut self,
        arguments: &Self::Arguments,
        shapes: AntijoinShapes<'_>,
        ctx: AntijoinContext<'_>,
    ) -> Result<(), OperatorFault>;
    /// Probe one key through a tiny scan, reversed hash lookup or the right-hand index.
    fn probe_single(
        &mut self,
        left_ord: ColumnNumber,
        right_ord: ColumnNumber,
        policy: ProbePolicy,
    ) -> Result<(), OperatorFault>;
    /// Probe all keys in selectivity order, switching to a composite hash for skewed runs.
    fn probe_multiple(
        &mut self,
        ordered_left: &[ColumnNumber],
        ordered_right: &[ColumnNumber],
        policy: ProbePolicy,
    ) -> Result<(), OperatorFault>;
}
