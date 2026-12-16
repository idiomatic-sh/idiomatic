//! Native reads for a single bound worker invocation.
use crate::kernels::types::BoundCondition;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
use crate::steps::types::SourceOrdinal;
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

    /// Select the partner rows for the supplied driving keys.
    ///
    /// # Errors
    /// Returns a fault for malformed projections or unavailable native data.
    fn partner<'t>(
        self,
        condition: BoundCondition<'_>,
        partner: SourceOrdinal,
        driving: &S::Reader<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<NativePartner<S::Reader<'t>>, OperatorFault>
    where
        S: 't;
}
