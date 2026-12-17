//! Worker handover, file handover intake, transfer vocabulary, and packing helper types.
use crate::cross_file::concepts::joined::types::{LanguageNotes, OwnedCutFrontier};
use crate::cross_file::types::Handover;
use crate::scan::types::AbsentWord;

use crate::scan::concepts::crossing_origins::types::CarriedBlock;
use crate::scan::types::BindingPlace;

use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::author::types::Bytes;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::FrozenDictionary;

use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// A word slot index in a worker's transfer-world dictionary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WordSlot(pub u64);

/// Whether a worker handover's suffix has been finalized by `CrossFileServicePort::receive`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FinalizeState {
    /// Still accepting file intakes.
    Open,
    /// Suffix frozen by `receive` (or lazily at `cross_file`).
    Finalized,
}

/// Whether a [`FileHandoverWriter`] was opened while its owning [`Handover`] was still open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntakeState {
    /// Owner was open when `Handover::file` was called; sink writes are accepted.
    Open,
    /// Owner was already finalized; sink writes are refused and nothing commits on drop.
    Finalized,
}

/// Packed carried block stored with its [`CarriedBlock`] identifier.
pub(crate) struct CarriedEntry<K> {
    /// Carried block identity within the file.
    pub block: CarriedBlock,
    /// Packed block in transfer-world numbering.
    pub packed: K,
}

/// Exclusive ending byte offset into [`PackedSuffix::bytes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SuffixEnd(pub usize);

/// Flat contiguous storage for finalized transfer-world word spellings using two allocations
/// instead of one heap allocation per word.
#[derive(Debug, Default)]
pub(crate) struct PackedSuffix {
    /// Concatenated raw byte spellings of all stored words.
    pub bytes: Bytes,
    /// Cumulative exclusive ending byte offsets into `bytes` (one entry per stored word).
    pub ends: Vec<SuffixEnd>,
}

/// One frontier recorded for a `(file, binding, request)` triple during scanning.
#[derive(Clone, Debug)]
pub(crate) struct FrontierRecord {
    /// File identifier.
    pub file: FileId,
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Owned cut frontier payload.
    pub part: OwnedCutFrontier,
}

/// Committed data for one non-silent file inside a worker's [`Handover`].
pub(crate) struct FileHandoverRecord<S>
where
    S: Tables,
{
    /// File identifier passed to `CrossFileSinkServicePort`.
    pub file: FileId,
    /// Packed carried blocks published for this file in publication order.
    pub blocks: Box<[CarriedEntry<S::Packed>]>,
    /// Cut frontiers emitted for this file.
    pub frontiers: Box<[FrontierRecord]>,
    /// Per-file project notes if `notes` was called.
    pub notes: Option<LanguageNotes>,
    /// Manifest text if `manifest` was called.
    pub manifest: Option<ManifestText>,
}

/// The intake for one file passed to `ScanServicePort::scan` as its `CrossFileSinkServicePort`; silent when untouched.
pub(super) struct FileHandoverWriter<'h, S, I, P>
where
    S: Tables,
{
    /// Service selected at worker construction.
    pub(crate) dictionaries: &'h I,
    /// The packing service bound by this transfer's owner.
    pub(crate) packing: &'h P,
    /// Owning worker handover.
    pub(crate) handover: &'h mut Handover<S>,
    /// Whether the owning handover was open when this intake was created.
    pub(crate) intake: IntakeState,
    /// File identifier recorded by the first sink call on this file.
    pub(crate) file: Option<FileId>,
    /// Packed blocks published during `carry`, in publication order.
    pub(crate) blocks: Vec<CarriedEntry<S::Packed>>,
    /// Map from `CarriedBlock` to position in `blocks` to replace or reuse cleanly.
    pub(crate) block_positions: FxHashMap<CarriedBlock, Count>,
    /// Cut frontiers recorded for this file.
    pub(crate) frontiers: Vec<FrontierRecord>,
    /// Per-file project notes recorded for this file.
    pub(crate) notes: Option<LanguageNotes>,
    /// Manifest text recorded for this file.
    pub(crate) manifest: Option<ManifestText>,
    /// Most recent `RequestPlace` recorded in `handover.dispatched_requests` for this file.
    pub(crate) last_dispatched_request: Option<RequestPlace>,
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
