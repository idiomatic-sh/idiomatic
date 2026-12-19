//! Worker handover, transfer vocabulary, and packing helper types.
use crate::answers::types::AbsentWord;
use crate::cross_file::types::Handover;
use ryo_language::author::types::SourcePath;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Whether a file intake was opened while its owning handover was still open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntakeState {
    /// Owner was open when `Handover::file` was called; sink writes are accepted.
    Open,
    /// Owner was already finalized; sink writes are refused and nothing commits on drop.
    Finalized,
}

/// Empty calls may have no program dictionary to seed the destination.
#[derive(Clone, Copy, Debug)]
pub enum SeedPrefix<'a> {
    /// No program selected.
    Empty,
    /// Shared prefix of the first selected program.
    Program(&'a FrozenDictionary),
}

/// Coordinator-approved vocabulary prefix with its reserved absence policy.
pub(crate) struct TransferSeed<'a>(pub(crate) &'a FrozenDictionary, pub(crate) AbsentWord);

/// Crate-internal wrapper for a [`Handover`] seeded from [`TransferSeed`].
pub(crate) struct SeededHandover<S: Tables>(pub(crate) Handover<S>);

/// Deduplicated sorted word spellings and source paths collected across worker handovers.
pub(super) struct DistinctVocabulary<'a> {
    /// Sorted unique non-prefix UTF-8 word spellings across all handed final suffixes.
    pub(super) words: Vec<TextBytes<'a>>,
    /// Sorted unique source paths across all handed path tables.
    pub(super) paths: Vec<SourcePath<'a>>,
}
