//! Cross-file joined handover state (`JoinedHandovers`) and operator phase input/resource types.

use crate::cross_file::types::{DispatchedRequest, LanguageNotes, OwnedCutFrontier};
use crate::scan::types::{BindingPlace, CarriedBlock, RequestPlace};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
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
use std::sync::Arc;

/// Total count of renumbered packed blocks produced during handover join.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BlockCount(pub u64);

/// Key identifying one packed carried block in [`JoinedHandovers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockKey {
    /// Visited file identifier.
    pub file: FileId,
    /// Carried block identifier within `file`.
    pub block: CarriedBlock,
}

/// Key identifying one `(file, binding, request)` frontier slot in [`JoinedHandovers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FrontierSlotKey {
    /// File identifier.
    pub file: FileId,
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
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
pub enum InventoryPresence {
    /// Request inventory is empty.
    Empty,
    /// Request inventory lists at least one file.
    NonEmpty,
}

/// Coordinator-joined handovers in deterministic file order with renumbered packed blocks.
#[derive(Debug)]
pub struct JoinedHandovers<S>
where
    S: Tables,
{
    /// Unified coordinator dictionary after deterministic file-order renumbering.
    pub words: Dictionary,
    /// Unified repository paths indexed by coordinator file ordinal.
    pub paths: Vec<FilePath>,
    /// Reverse lookup from path to coordinator file ordinal.
    pub path_ids: FxHashMap<FilePath, FileId>,
    /// Renumbered packed blocks keyed by [`BlockKey`], transferred into last-reader retention before shard evaluation.
    pub blocks: FxHashMap<BlockKey, Arc<S::Packed>>,
    /// Cut frontiers keyed by `(FileId, BindingPlace, RequestPlace)`, transferred into last-reader retention before shard evaluation.
    pub frontiers: FxHashMap<FrontierSlotKey, Arc<OwnedCutFrontier>>,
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
pub struct ShardPaths<'a> {
    /// Read-only coordinator paths indexed by joined file ordinal `0..base_paths.len()`.
    pub(crate) base_paths: &'a [FilePath],
    /// Read-only reverse lookup for `base_paths`.
    pub(crate) base_path_ids: &'a FxHashMap<FilePath, FileId>,
    /// Shard-local overflow paths appended past `base_paths.len()`.
    pub(crate) extra_paths: Vec<FilePath>,
    /// Reverse lookup for `extra_paths`.
    pub(crate) extra_path_ids: FxHashMap<FilePath, FileId>,
}

/// Cross-file operator inputs implementing `ryo_operators::PlanInputs<S>` with
/// `RunPhase::AfterLastFile` and an empty syntax tree.
#[derive(Debug)]
pub struct PhaseInputs<'a, S, T>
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
#[derive(Debug)]
pub struct PhaseResources<'a, I> {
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

/// One collected cell in the active file and text numbering.
pub(super) struct MappedCell(pub(super) CellWord);

/// Joined crossing frontier tables keyed by crossing ordinal (`InputNumber`).
#[repr(transparent)]
#[derive(Debug)]
pub struct JoinedFrontierTables<T>(pub FxHashMap<InputNumber, T>);

impl<T> Default for JoinedFrontierTables<T> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<T> core::ops::Deref for JoinedFrontierTables<T> {
    type Target = FxHashMap<InputNumber, T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> core::ops::DerefMut for JoinedFrontierTables<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T> IntoIterator for JoinedFrontierTables<T> {
    type Item = (InputNumber, T);
    type IntoIter = std::collections::hash_map::IntoIter<InputNumber, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}
