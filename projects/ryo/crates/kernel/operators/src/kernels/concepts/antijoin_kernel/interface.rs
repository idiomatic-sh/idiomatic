//! Run ordinary and restricted antijoin probes.
use crate::operator_catalog::collections::operators::antijoin::types::{
    AntijoinContext, AntijoinShapes, ProbePolicy,
};
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowNumber;

/// Run ordinary and restricted antijoin probes.
pub(crate) trait AntijoinKernelServicePort {
    /// Bound arguments supplied for this item.
    type Arguments;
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

/// Probe an ordered pair of borrowed composite key projections.
pub(crate) trait CompositeProbeServicePort {
    /// Compare all cells, including when two distinct keys have the same hash.
    fn keys_equal(&self, left_row: RowNumber, right_row: RowNumber) -> bool;
    /// Index the right table and stream unmatched rows of the left suffix.
    fn unmatched_against_right(
        self,
        left: RowNumbers,
        right: RowNumbers,
        start_row: RowNumber,
    ) -> impl Iterator<Item = RowNumber>;
    /// Group the left suffix and scan until every distinct key has matched.
    fn unmatched_left_groups(
        self,
        left: RowNumbers,
        right: RowNumbers,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault>;
}
