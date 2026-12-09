//! Worker handover, file handover intake, transfer vocabulary, and packing helper types.

use crate::cross_file::concepts::joined::types::{LanguageNotes, OwnedCutFrontier};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarrySource};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, LanguageNumber, ManifestText};
use ryo_relations::{FileId, UnknownName};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{CellWord, ColumnNumber, Count, Half, Tables};
use std::fmt;

/// A word slot index in a worker's transfer-world dictionary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct WordSlot(pub u64);

/// Whether a worker handover's suffix has been finalized by `CrossFile::receive`.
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

/// Per-worker canonical file and word renumbering tables produced during handover join.
pub(crate) struct CanonicalMaps {
    /// Worker-local file ID -> joined canonical file ID per worker.
    pub file_maps: Vec<Vec<Half>>,
    /// Worker-local word ID -> joined canonical word ID per worker.
    pub word_maps: Vec<Vec<Half>>,
}

/// The packing capability and numbering for one source and destination.
pub(crate) struct WorkerTransfer<'a, S, N> {
    /// Packing store or worker buffers.
    pub store: &'a mut S,
    /// Per-source file and symbol mapper.
    pub numbers: &'a mut N,
}

/// Per-source mapper translating scan-side file and symbol IDs into a worker's [`Handover`].
pub(crate) struct SourceNumbers<'a, S>
where
    S: Tables,
{
    /// Source file paths, dictionary, reserved reasons, and absent identity.
    pub source: CarrySource<'a>,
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
    pub blocks: Vec<CarriedEntry<S::Packed>>,
    /// Cut frontiers emitted for this file.
    pub frontiers: Vec<FrontierRecord>,
    /// Per-file project notes if `notes` was called.
    pub notes: Option<LanguageNotes>,
    /// Manifest text if `manifest` was called.
    pub manifest: Option<ManifestText>,
}

/// Internal state of one worker's held hand-overs, wrapped by [`Handover`].
pub(crate) struct HandoverState<S>
where
    S: Tables,
{
    /// Frozen program prefix retained cheaply so coordinator join seeds the exact same words.
    pub prefix: FrozenDictionary,
    /// Transfer-world dictionary seeded from the frozen prefix plus reserved vocabularies.
    pub words: Dictionary,
    /// Exclusive end of the shared prefix (frozen dictionary + reserved vocabulary reasons).
    pub prefix_count: WordSlot,
    /// Destination reserved absent word identity.
    pub absent: AbsentWord,
    /// Reserved destination reason IDs per language in declaration order.
    pub reserved_reasons: FxHashMap<LanguageNumber, Vec<TextId>>,
    /// Distinct file paths interned on first encounter in this worker's transfer world.
    pub paths: Vec<FilePath>,
    /// Reverse lookup from path to worker-local file ordinal.
    pub path_ids: FxHashMap<FilePath, FileId>,
    /// Committed non-silent file records in worker visitation order.
    pub records: Vec<FileHandoverRecord<S>>,
    /// Finalized suffix word spellings past `prefix_count`, populated by `receive`.
    pub finalized_suffix: Vec<Bytes>,
    /// Whether `receive` has finalized this shard's suffix.
    pub finalized: FinalizeState,
}

/// One worker's held hand-overs, packed blocks only (`S::Packed`), with suffix texts past prefix.
pub struct Handover<S>
where
    S: Tables,
{
    /// Internal handover state.
    inner: HandoverState<S>,
}

impl<S> fmt::Debug for Handover<S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Handover))
            .field(stringify!(records), &self.inner.records.len())
            .field(stringify!(paths), &self.inner.paths.len())
            .field(stringify!(finalized), &self.inner.finalized)
            .finish_non_exhaustive()
    }
}

impl<S> AsRef<HandoverState<S>> for Handover<S>
where
    S: Tables,
{
    fn as_ref(&self) -> &HandoverState<S> {
        &self.inner
    }
}

impl<S> AsMut<HandoverState<S>> for Handover<S>
where
    S: Tables,
{
    fn as_mut(&mut self) -> &mut HandoverState<S> {
        &mut self.inner
    }
}

impl<S> From<HandoverState<S>> for Handover<S>
where
    S: Tables,
{
    fn from(inner: HandoverState<S>) -> Self {
        Self { inner }
    }
}

impl<S> From<Handover<S>> for HandoverState<S>
where
    S: Tables,
{
    fn from(value: Handover<S>) -> Self {
        value.inner
    }
}

/// Internal state of one file's intake, wrapped by [`FileHandover`].
pub(crate) struct FileHandoverState<'h, S>
where
    S: Tables,
{
    /// Owning worker handover.
    pub handover: &'h mut Handover<S>,
    /// Whether the owning handover was open when this intake was created.
    pub intake: IntakeState,
    /// File identifier recorded by the first sink call on this file.
    pub file: Option<FileId>,
    /// Packed blocks published during `carry`, in publication order.
    pub blocks: Vec<CarriedEntry<S::Packed>>,
    /// Map from `CarriedBlock` to position in `blocks` to replace or reuse cleanly.
    pub block_positions: FxHashMap<CarriedBlock, Count>,
    /// Cut frontiers recorded for this file.
    pub frontiers: Vec<FrontierRecord>,
    /// Per-file project notes recorded for this file.
    pub notes: Option<LanguageNotes>,
    /// Manifest text recorded for this file.
    pub manifest: Option<ManifestText>,
}

/// The intake for one file passed to `Scan::scan` as its `CrossFileSink`; silent when untouched.
pub struct FileHandover<'h, S>
where
    S: Tables,
{
    /// Internal file-intake state.
    inner: FileHandoverState<'h, S>,
}

impl<'h, S> From<FileHandoverState<'h, S>> for FileHandover<'h, S>
where
    S: Tables,
{
    fn from(inner: FileHandoverState<'h, S>) -> Self {
        Self { inner }
    }
}

impl<S> fmt::Debug for FileHandover<'_, S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(FileHandover))
            .field(stringify!(file), &self.inner.file)
            .field(stringify!(blocks), &self.inner.blocks.len())
            .field(stringify!(frontiers), &self.inner.frontiers.len())
            .finish_non_exhaustive()
    }
}

impl<'h, S> AsMut<FileHandoverState<'h, S>> for FileHandover<'h, S>
where
    S: Tables,
{
    fn as_mut(&mut self) -> &mut FileHandoverState<'h, S> {
        &mut self.inner
    }
}
