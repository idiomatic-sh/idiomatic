//! Cross-file joined handover state (`JoinedHandovers`) and operator phase input/resource types.

use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::types::{BindingPlace, PartialRead};

use crate::scan::errors::FileRefusal;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::InputNumber;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::cells::types::FileId;
use ryo_symbols::{intern::types::Dictionary, lookup::types::TextId};
use ryo_table::{
    table::types::CellWord, worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::tree_read::types::FileColumns;
use std::sync::{Arc, RwLock};

/// Total count of renumbered packed blocks produced during handover join.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BlockCount(pub u64);

/// Per-file project notes paired with their claiming language.
#[derive(Clone, Debug)]
pub(crate) struct LanguageNotes {
    /// Language that emitted the notes.
    pub language: LanguageNumber,
    /// Opaque language notes payload.
    pub bytes: Bytes,
}

/// Key identifying one packed carried block in [`JoinedHandovers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct BlockKey {
    /// Visited file identifier.
    pub file: FileId,
    /// Carried block identifier within `file`.
    pub block: CarriedBlock,
}

/// Owned copy of one per-file [`crate::scan::concepts::crossing_origins::types::CutFrontier`].
#[derive(Clone, Debug)]
pub(crate) enum OwnedCutFrontier {
    /// Cut inputs produced rows with optional per-file partial reads.
    Rows {
        /// One carried input per cut crossing in crossing order.
        inputs: Box<[CarriedInput]>,
        /// Per-file partial reads affecting this binding.
        partial: Box<[PartialRead]>,
    },
    /// Every cut input was empty, with optional per-file partial reads.
    Empty {
        /// Per-file partial reads affecting this binding.
        partial: Box<[PartialRead]>,
    },
    /// File failed syntax parsing; closed rules skip it.
    SyntaxRejected,
    /// File refused with a fatal error; closed rules propagate it.
    Refused(FileRefusal),
}

/// Key identifying one `(file, binding, request)` frontier slot in [`JoinedHandovers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct FrontierSlotKey {
    /// File identifier.
    pub file: FileId,
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
}

/// Whether a packed carried block is currently retained in [`JoinedHandovers`].
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockPresence {
    /// Block is still retained and readable.
    Present,
    /// Block was already released or never inserted.
    Absent,
}

/// Per-file witness recording that scan dispatch delivered frontiers for `(file, request)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct DispatchedRequest {
    /// File identifier in scan/request numbering.
    pub file: FileId,
    /// Request ordinal that completed cut dispatch on `file`.
    pub request: RequestPlace,
}

/// Whether a `(file, request)` pair recorded cut-frontier dispatch completion during scanning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DispatchPresence {
    /// Scan dispatch completed for `(file, request)`, so an absent frontier slot is proved empty.
    Dispatched,
    /// Scan dispatch never delivered any frontier for `(file, request)`.
    Missing,
}

/// Whether the request declared a non-empty project inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InventoryPresence {
    /// Request inventory is empty.
    Empty,
    /// Request inventory lists at least one file.
    NonEmpty,
}

/// Coordinator-joined handovers in deterministic file order with renumbered packed blocks.
pub(crate) struct JoinedHandovers<S>
where
    S: Tables,
{
    /// Unified coordinator dictionary after deterministic file-order renumbering.
    pub words: Dictionary,
    /// Unified repository paths indexed by coordinator file ordinal.
    pub paths: Vec<FilePath>,
    /// Reverse lookup from path to coordinator file ordinal.
    pub path_ids: FxHashMap<FilePath, FileId>,
    /// Renumbered packed blocks keyed by [`BlockKey`], released concurrently once last reader completes.
    pub blocks: RwLock<FxHashMap<BlockKey, Arc<S::Packed>>>,
    /// Cut frontiers keyed by `(FileId, BindingPlace, RequestPlace)`, released concurrently once last reader completes.
    pub frontiers: RwLock<FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>>,
    /// Sorted, deduplicated `(FileId, RequestPlace)` pairs that completed cut dispatch during scan.
    pub dispatched_requests: Vec<DispatchedRequest>,
    /// Per-file project notes keyed by `FileId`.
    pub notes: FxHashMap<FileId, LanguageNotes>,
    /// Per-file manifest text keyed by `FileId`.
    pub manifests: FxHashMap<FileId, ManifestText>,
}

/// Shard path table borrowing the coordinator's read-only joined paths and interning only
/// shard-local overflow paths into a small private overlay.
#[derive(Debug)]
pub(crate) struct ShardPaths<'a> {
    /// Read-only coordinator paths indexed by joined file ordinal `0..base_paths.len()`.
    pub base_paths: &'a [FilePath],
    /// Read-only reverse lookup for `base_paths`.
    pub base_path_ids: &'a FxHashMap<FilePath, FileId>,
    /// Shard-local overflow paths appended past `base_paths.len()`.
    pub extra_paths: Vec<FilePath>,
    /// Reverse lookup for `extra_paths`.
    pub extra_path_ids: FxHashMap<FilePath, FileId>,
}

/// Step-scoped cross-file syntax renderer that reports unsupported for every request in order.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PhaseRender;

/// Cross-file operator inputs implementing `ryo_operators::PlanInputs<S>` with
/// `RunPhase::AfterLastFile` and an empty syntax tree.
pub(crate) struct PhaseInputs<'a, S, T>
where
    S: Tables,
{
    /// Admitted subject file numbers for this request.
    pub admitted: &'a [CellWord],
    /// Pre-bound relation tables (project relations, `filesystem.file`, aliased hosts) keyed by `RelationInput`.
    pub facts: &'a FxHashMap<RelationInput, S::Table>,
    /// Pre-bound host tables keyed by `HostedNumber`.
    pub hosted: &'a FxHashMap<HostedNumber, S::Table>,
    /// Joined carried frontier populations keyed by crossing ordinal (`InputNumber`).
    pub frontiers: &'a FxHashMap<InputNumber, S::Table>,
    /// Empty syntax tree (no file is open during the cross-file phase).
    pub empty_tree: &'a FileColumns,
    /// Lookup selected by the phase worker.
    pub reader: &'a T,
}

/// Cross-file resources implementing `ryo_operators::Resources`.
pub(crate) struct PhaseResources<'a, I> {
    /// Resolve worker-local spellings.
    pub dictionaries: &'a I,
    /// Mutable worker dictionary for symbol lookups and interning.
    pub symbols: &'a mut Dictionary,
    /// Shared coordinator base paths indexed by joined file ordinal `0..base_paths.len()`.
    pub base_paths: &'a [FilePath],
    /// Shard-local overlay paths appended past `base_paths.len()`.
    pub extra_paths: &'a [FilePath],
    /// Loaded reserved absent word identity.
    pub absent: TextId,
}

/// Closed inputs already have their tables when handed to the evaluator.
pub(crate) struct PhaseFillWriter<P, W, D>(pub P, pub W, pub D);
