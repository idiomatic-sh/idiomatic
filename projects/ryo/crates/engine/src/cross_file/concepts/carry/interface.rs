//! Private worker-transfer numbering contract resolving source file and word identities.
use super::types::IntakeState;
use super::types::SeedPrefix;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::Handover;

use crate::cross_file::types::Handovers;
use crate::scan::interface::CrossFileSinkServicePort;

use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::errors::TableError;

use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait CarryServicePort<D: InternServicePort>: Send + Sync {
    /// Coordinator borrowing the destination store.
    type Join<'a, S>: From<(&'a Self, &'a mut S)> + JoinServicePort<S>
    where
        S: Tables + 'a,
        Self: 'a;
    /// Opens the intake for the next file, handed to `ScanServicePort::scan` as its `CrossFileSinkServicePort`.
    ///
    /// If this handover has already been finalized by `CrossFileServicePort::receive`, the returned intake
    /// refuses `carry` calls and commits nothing on drop.
    #[must_use = "Pass FileHandoverWriter to ScanServicePort::scan; a silent intake commits nothing on drop."]
    fn file<'a, S>(
        &'a self,
        handover: &'a mut Handover<S>,
    ) -> impl CrossFileSinkServicePort<S, D::Instruments> + AsRef<IntakeState> + 'a
    where
        S: Tables;
    /// Finalizes one shard's transfer-world suffix once after all file sinks have dropped.
    fn finalize_handover<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables;
}
/// A coordinator joining into its own bound destination store.
pub trait JoinServicePort<S: Tables> {
    /// Joins every worker's handover in canonical sorted order and renumbers each packed block once.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::TooManyRows`] if combined distinct paths exceed `u32::MAX`.
    fn join_handovers(
        self,
        handed: Handovers<S>,
        base_prefix: SeedPrefix<'_>,
    ) -> Result<JoinedHandovers<S>, TableError>;
}
