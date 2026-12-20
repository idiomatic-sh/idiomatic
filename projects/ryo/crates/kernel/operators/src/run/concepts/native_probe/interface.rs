//! Native reads for a single bound worker invocation.
use crate::kernels::types::BoundCondition;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::native_keyed::schema::{BucketedScan, KeyProbeResult};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Probe a tree directly or decline the shortcut before the normal source read.
pub trait NativeProbeServicePort<S: Tables> {
    /// Select rows matching a finite set of literal kind or field words.
    ///
    /// # Errors
    /// Returns reader or materialization faults for a selected bucket.
    fn select_bucket<'t>(
        self,
        ordinal: SourceOrdinal,
        condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: 't;

    /// Project only the native syntax tree rows of `(target, ordinal)` matching `keys` on `column`.
    ///
    /// # Errors
    /// Returns materialization or validation faults when a native source is malformed.
    fn project_keys(
        self,
        target: PlanNodeId,
        ordinal: SourceOrdinal,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<KeyProbeResult<S::Table, S::DistinctKeys>, OperatorFault>;
}
