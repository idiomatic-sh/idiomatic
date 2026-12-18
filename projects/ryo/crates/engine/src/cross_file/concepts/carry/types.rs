//! Worker handover, file handover intake, transfer vocabulary, and packing helper types.
use crate::answers::types::AbsentWord;
use crate::cross_file::types::{CarriedEntry, FrontierRecord, Handover, LanguageNotes};

use crate::scan::types::CarriedBlock;

use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::FrozenDictionary;

use ryo_table::table::types::Count;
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

/// Maps one worker handover file intake.
pub(super) struct HandoverWriterState<'h, S, D, P>
where
    S: Tables,
{
    /// Service selected at worker construction.
    pub(super) dictionaries: &'h D,
    /// The packing service bound by this transfer's owner.
    pub(super) packing: &'h P,
    /// Owning worker handover.
    pub(super) handover: &'h mut Handover<S>,
    /// Whether the owning handover was open when this intake was created.
    pub(super) intake: IntakeState,
    /// File identifier recorded by the first sink call on this file.
    pub(super) file: Option<FileId>,
    /// Packed blocks published during `carry`, in publication order.
    pub(super) blocks: Vec<CarriedEntry<S::Packed>>,
    /// Map from `CarriedBlock` to position in `blocks` to replace or reuse cleanly.
    pub(super) block_positions: FxHashMap<CarriedBlock, Count>,
    /// Cut frontiers recorded for this file.
    pub(super) frontiers: Vec<FrontierRecord>,
    /// Per-file project notes recorded for this file.
    pub(super) notes: Option<LanguageNotes>,
    /// Manifest text recorded for this file.
    pub(super) manifest: Option<ManifestText>,
    /// Most recent `RequestPlace` recorded in `handover.dispatched_requests` for this file.
    pub(super) last_dispatched_request: Option<RequestPlace>,
}

/// Coordinator-approved vocabulary prefix with its reserved absence policy.
pub(crate) struct TransferSeed<'a>(pub(crate) &'a FrozenDictionary, pub(crate) AbsentWord);
