//! Private worker-transfer numbering contract resolving source file and word identities.
use super::types::{FileHandover, Handover};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::Handovers;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The worker's numbering for one source in the current destination.
pub(crate) trait CarryNumbers {
    /// Resolve the source path in the transfer world, reusing its id or assigning one on first use.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source file cannot be resolved.
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError>;

    /// Resolve the source spelling or reserved absent id in the destination; propagate either word refusal.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source word cannot be resolved.
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError>;
}
/// Operations available to the cross-file coordinator.
pub(crate) trait CarryServicePort<D: InternServicePort>: Send + Sync {
    /// Opens the intake for the next file, handed to `ScanServicePort::scan` as its `CrossFileSink`.
    ///
    /// If this handover has already been finalized by `CrossFileServicePort::receive`, the returned intake
    /// refuses `carry` calls and commits nothing on drop.
    #[must_use = "Pass FileHandover to ScanServicePort::scan; a silent intake commits nothing on drop."]
    fn file<'a, S>(&'a self, handover: &'a mut Handover<S>) -> FileHandover<'a, S, D>
    where
        S: Tables;
    /// Finalizes one shard's transfer-world suffix once after all file sinks have dropped.
    fn finalize_handover<S>(&self, handover: &mut Handover<S>)
    where
        S: Tables;
    /// Joins every worker's handover in canonical sorted order and renumbers each packed block once.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::TooManyRows`] if combined distinct paths exceed `u32::MAX`.
    fn join_handovers<S>(
        &self,
        handed: Handovers<S>,
        base_prefix: Option<&FrozenDictionary>,
        store: &mut S,
    ) -> Result<JoinedHandovers<S>, TableError>
    where
        S: Tables;
}
