//! Worker handover, file handover intake, transfer vocabulary, and packing helper types.
use crate::cross_file::concepts::joined::types::{
    DispatchedRequest, LanguageNotes, OwnedCutFrontier,
};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarrySource};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, LanguageNumber, ManifestText};
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::UnknownName;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};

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

/// Whether a [`FileHandover`] was opened while its owning [`Handover`] was still open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntakeState {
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

/// One source table offered to [`WorkerTransfer`].
pub(crate) struct CarryBlock<'t, B, T> {
    /// Block identifier passed through to the publish callback.
    pub block: B,
    /// Source table handle to pack.
    pub table: &'t T,
    /// Retained column ordinals; unmentioned columns collapse to NULL constants.
    pub retained: &'t [ColumnNumber],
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

/// The packing capability and numbering for one source and destination.
pub(crate) struct WorkerTransfer<'a, S, N> {
    /// Restricted packing loan, borrowed for this transfer.
    pub store: S,
    /// Per-source file and symbol mapper.
    pub numbers: &'a mut N,
}

/// Per-source mapper translating scan-side file and symbol IDs into a worker's [`Handover`].
pub(crate) struct SourceNumbers<'a, S, I>
where
    S: Tables,
{
    /// Source file paths, dictionary, reserved reasons, and absent identity.
    pub source: CarrySource<'a>,
    /// Resolve the destination spelling.
    pub dictionaries: &'a I,
    /// Destination worker handover owning transfer-world paths and words.
    pub handover: &'a mut Handover<S>,
    /// Per-source memoized file ID translations.
    pub files: FxHashMap<FileId, CellWord>,
    /// Per-source memoized word ID translations (pre-seeded with reserved reasons).
    pub words: FxHashMap<TextId, CellWord>,
}

/// One reader's declared unknown reasons in declaration order for seeding a worker handover.
#[derive(Clone, Copy, Debug)]
pub struct TransferVocabulary<'a> {
    /// Language index matching `FileLanguage::Claimed(language)` during scanning.
    pub language: LanguageNumber,
    /// Declared unknown reasons for `language`, in declaration order.
    pub reasons: &'a [UnknownName],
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
    /// File identifier passed to `CrossFileSink`.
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

/// One worker's held hand-overs, packed blocks only (`S::Packed`), with suffix texts past prefix.
pub struct Handover<S>
where
    S: Tables,
{
    /// Frozen program prefix retained cheaply so coordinator join seeds the exact same words.
    pub(crate) prefix: FrozenDictionary,
    /// Transfer-world dictionary seeded from the frozen prefix plus reserved vocabularies.
    pub(crate) words: Dictionary,
    /// Exclusive end of the shared prefix (frozen dictionary + reserved vocabulary reasons).
    pub(crate) prefix_count: WordSlot,
    /// Destination reserved absent word identity.
    pub(crate) absent: AbsentWord,
    /// Reserved destination reason IDs per language in declaration order.
    pub(crate) reserved_reasons: FxHashMap<LanguageNumber, Vec<TextId>>,
    /// Distinct file paths interned on first encounter in this worker's transfer world.
    pub(crate) paths: Vec<FilePath>,
    /// Reverse lookup from path to worker-local file ordinal.
    pub(crate) path_ids: FxHashMap<FilePath, FileId>,
    /// Committed non-silent file records in worker visitation order.
    pub(crate) records: Vec<FileHandoverRecord<S>>,
    /// Per-file request completion witnesses recorded whenever `FileHandover::frontier` is called.
    pub(crate) dispatched_requests: Vec<DispatchedRequest>,
    /// Reserved vocabulary word spellings between `prefix.count()` and `prefix_count`, captured on finalization.
    pub(crate) reserved_prefix: PackedSuffix,
    /// Finalized suffix word spellings past `prefix_count`, populated by `receive`.
    pub(crate) finalized_suffix: PackedSuffix,
    /// Whether `receive` has finalized this shard's suffix.
    pub(crate) finalized: FinalizeState,
}

impl<S> Debug for Handover<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Handover))
            .field(stringify!(records), &self.records.len())
            .field(stringify!(paths), &self.paths.len())
            .field(stringify!(finalized), &self.finalized)
            .finish_non_exhaustive()
    }
}

/// The intake for one file passed to `ScanServicePort::scan` as its `CrossFileSink`; silent when untouched.
pub struct FileHandover<'h, S, I>
where
    S: Tables,
{
    /// Service selected at worker construction.
    pub(crate) dictionaries: &'h I,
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

impl<S, I> Debug for FileHandover<'_, S, I>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileHandover))
            .field(stringify!(file), &self.file)
            .field(stringify!(blocks), &self.blocks.len())
            .field(stringify!(frontiers), &self.frontiers.len())
            .finish_non_exhaustive()
    }
}
