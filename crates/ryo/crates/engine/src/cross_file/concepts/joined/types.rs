//! Cross-file joined handover state (`JoinedHandovers`) and operator phase input/resource types.

use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead};
use crate::scan::errors::FileRefusal;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, LanguageNumber, ManifestText, SourcePath};
use ryo_operators::{AdmittedSubjects, FrontierPlace, HostedNumber, InputNumber, RelationInput};
use ryo_relations::FileId;
use ryo_symbols::{Dictionary, TextId};
use ryo_table::{CellWord, Count, TableError, Tables};
use ryo_tree::FileTree;
use std::sync::{Arc, PoisonError, RwLock};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockPresence {
    /// Block is still retained and readable.
    Present,
    /// Block was already released or never inserted.
    Absent,
}

/// Validates that a file count/index fits within `u32` and converts it to a [`FileId`].
///
/// # Errors
///
/// Returns [`TableError::TooManyRows`] when `ordinal > u32::MAX`.
pub(crate) fn checked_file_id(ordinal: Count) -> Result<FileId, TableError> {
    u32::try_from(usize::from(ordinal))
        .map(FileId::from)
        .map_err(|_err| TableError::TooManyRows)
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
    /// Per-file project notes keyed by `FileId`.
    pub notes: FxHashMap<FileId, LanguageNotes>,
    /// Per-file manifest text keyed by `FileId`.
    pub manifests: FxHashMap<FileId, ManifestText>,
}

impl<S> JoinedHandovers<S>
where
    S: Tables,
{
    /// Interns `path` in the coordinator's joined file numbering and returns its ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::TooManyRows`] when the distinct path count exceeds `u32::MAX`.
    pub(crate) fn intern_path(&mut self, path: SourcePath<'_>) -> Result<FileId, TableError> {
        let owned = FilePath::from(path.as_ref().to_owned());
        if let Some(&existing) = self.path_ids.get(&owned) {
            return Ok(existing);
        }
        let id = checked_file_id(Count::from(self.paths.len()))?;
        self.paths.push(owned.clone());
        let _prev = self.path_ids.insert(owned, id);
        Ok(id)
    }

    /// Inserts one packed carried block before shard execution begins.
    pub(crate) fn insert_block(&mut self, key: BlockKey, packed: S::Packed) {
        let guard = self
            .blocks
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let _prev = guard.insert(key, Arc::new(packed));
    }

    /// Inserts one cut frontier before shard execution begins.
    pub(crate) fn insert_frontier(&mut self, key: FrontierSlotKey, frontier: OwnedCutFrontier) {
        let guard = self
            .frontiers
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let _prev = guard.insert(key, Arc::new(frontier));
    }

    /// Clones the shared handle to one packed carried block without holding the lock across work.
    pub(crate) fn get_block(&self, key: BlockKey) -> Option<Arc<S::Packed>> {
        let guard = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        guard.get(&key).map(Arc::clone)
    }

    /// Reports whether `key` is currently retained in `blocks`.
    pub(crate) fn contains_block(&self, key: BlockKey) -> BlockPresence {
        let guard = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        if guard.contains_key(&key) {
            BlockPresence::Present
        } else {
            BlockPresence::Absent
        }
    }

    /// Clones the shared handle to one cut frontier without holding the lock across work.
    pub(crate) fn get_frontier(&self, key: &FrontierSlotKey) -> Option<Arc<OwnedCutFrontier>> {
        let guard = self
            .frontiers
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.get(key).map(Arc::clone)
    }

    /// Releases one frontier slot immediately when its last reader finishes.
    pub(crate) fn release_frontier(&self, key: FrontierSlotKey) {
        let mut guard = self
            .frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let _removed = guard.remove(&key);
    }

    /// Releases one packed carried block immediately when its last reader finishes.
    pub(crate) fn release_block(&self, key: BlockKey) {
        let mut guard = self.blocks.write().unwrap_or_else(PoisonError::into_inner);
        let _removed = guard.remove(&key);
    }

    /// Drops any remaining unvisited carried blocks and frontiers during final cleanup.
    pub(crate) fn clear_unvisited(&self) {
        self.frontiers
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.blocks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Returns the number of currently retained packed blocks.
    #[cfg(test)]
    pub(crate) fn live_block_count(&self) -> Count {
        Count::from(
            self.blocks
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
        )
    }

    /// Returns the number of currently retained frontier slots.
    #[cfg(test)]
    pub(crate) fn live_frontier_count(&self) -> Count {
        Count::from(
            self.frontiers
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
        )
    }
}

/// Step-scoped cross-file syntax renderer that reports unsupported for every request in order.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PhaseRender;

/// Cross-file operator inputs implementing `ryo_operators::PlanInputs<S>` with
/// `RunPhase::AfterLastFile` and an empty syntax tree.
pub(crate) struct PhaseInputs<'a, S>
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
    pub empty_tree: &'a FileTree,
}

impl<'a, S> PhaseInputs<'a, S>
where
    S: Tables,
{
    /// Returns the borrowed admitted subjects slice wrapped for `RunPhase::AfterLastFile`.
    #[must_use = "Pass AdmittedSubjects to RunPhase::AfterLastFile."]
    pub(crate) const fn admitted_subjects(&self) -> AdmittedSubjects<'a> {
        AdmittedSubjects(self.admitted)
    }

    /// Looks up a joined frontier population by its `FrontierPlace`.
    pub(crate) fn frontier_table(&self, place: FrontierPlace) -> Option<&S::Table> {
        self.frontiers.get(&place.input)
    }
}

/// Cross-file resources implementing `ryo_operators::Resources`.
pub(crate) struct PhaseResources<'a> {
    /// Mutable worker dictionary for symbol lookups and interning.
    pub symbols: &'a mut Dictionary,
    /// Coordinator paths indexed by joined file ordinal.
    pub paths: &'a [FilePath],
    /// Loaded reserved absent word identity.
    pub absent: TextId,
}
