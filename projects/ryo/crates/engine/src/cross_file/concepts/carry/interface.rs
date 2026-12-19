//! Private worker-transfer numbering contract resolving source file and word identities.
use super::types::IntakeState;
use super::types::SeedPrefix;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::packing::interface::{
    CarryNumbersServicePort, PackingServicePort,
};
use crate::cross_file::types::Handover;

use crate::cross_file::types::Handovers;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::CarrySource;

use rustc_hash::FxHashMap;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellWord;

use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait CarryServicePort<D: InternServicePort>: Send + Sync {
    /// Packing policy selected for worker carryover blocks.
    type Packing: PackingServicePort;
    /// Borrow the packing policy.
    fn packing(&self) -> &Self::Packing;
    /// Borrow the word interning policy.
    fn dictionaries(&self) -> &D;
    /// Borrow the measurement adapter configured for carryover operations.
    fn instruments(&self) -> &D::Instruments;
    /// Per-source number translator bound to this service.
    type Numbers<'a, S>: From<(
            &'a Self,
            CarrySource<'a>,
            &'a mut Handover<S>,
            FxHashMap<FileId, CellWord>,
            FxHashMap<TextId, CellWord>,
        )> + CarryNumbersServicePort
    where
        S: Tables + 'a,
        Self: 'a;
    /// Coordinator borrowing the destination store.
    type Join<'a, S>: From<(&'a Self, &'a mut S)> + JoinServicePort<S>
    where
        S: Tables + 'a,
        Self: 'a;
    /// Active handover file intake opened for the next scanned file.
    type File<'a, S>: From<(&'a Self, &'a mut Handover<S>)>
        + CrossFileSinkServicePort<S, D::Instruments>
        + AsRef<IntakeState>
        + 'a
    where
        S: Tables + 'a,
        Self: 'a;
    /// Opens the intake for the next file, handed to `ScanServicePort::scan` as its `CrossFileSinkServicePort`.
    ///
    /// If this handover has already been finalized by `CrossFileServicePort::receive`, the returned intake
    /// refuses `carry` calls and commits nothing on drop.
    #[must_use = "Pass FileHandoverWriter to ScanServicePort::scan; a silent intake commits nothing on drop."]
    fn file<'a, S>(&'a self, handover: &'a mut Handover<S>) -> Self::File<'a, S>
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
