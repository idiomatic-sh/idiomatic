//! Worker handover, file handover intake, and transfer vocabulary types.

use crate::cross_file::concepts::joined::types::{
    LanguageNotes, OwnedCutFrontier, checked_file_id,
};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::CarriedBlock;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath, LanguageNumber, ManifestText, SourcePath};
use ryo_relations::{FileId, UnknownName};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{Count, Tables};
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

impl<S> Handover<S>
where
    S: Tables,
{
    /// Opens one worker's hand-over seeded with declared words and reserved unknown reasons.
    #[must_use = "Pass FileHandover from Handover::file to Scan::scan and finalize with CrossFile::receive."]
    pub fn new(
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
    ) -> Self {
        let mut words = ryo_symbols::intern::service::seeded(prefix);
        let mut reserved_reasons: FxHashMap<LanguageNumber, Vec<TextId>> = FxHashMap::default();
        for vocab in vocabularies {
            let mut ids = Vec::with_capacity(vocab.reasons.len());
            for reason in vocab.reasons {
                let spelling: &'static str = reason.text.into();
                ids.push(words.reserve(TextBytes::from(spelling.as_bytes())));
            }
            let _prev = reserved_reasons.insert(vocab.language, ids);
        }
        let prefix_count = WordSlot(u64::from(words.count()));
        Self {
            inner: HandoverState {
                prefix: prefix.clone(),
                words,
                prefix_count,
                absent,
                reserved_reasons,
                paths: Vec::new(),
                path_ids: FxHashMap::default(),
                records: Vec::new(),
                finalized_suffix: Vec::new(),
                finalized: FinalizeState::Open,
            },
        }
    }

    /// Opens the intake for the next file, handed to `Scan::scan` as its `CrossFileSink`.
    ///
    /// If this handover has already been finalized by `CrossFile::receive`, the returned intake
    /// refuses `carry` calls and commits nothing on drop.
    #[must_use = "Pass FileHandover to Scan::scan; a silent intake commits nothing on drop."]
    pub fn file(&mut self) -> FileHandover<'_, S> {
        let intake = match self.inner.finalized {
            FinalizeState::Open => IntakeState::Open,
            FinalizeState::Finalized => IntakeState::Finalized,
        };
        FileHandover {
            inner: FileHandoverState {
                handover: self,
                intake,
                file: None,
                blocks: Vec::new(),
                block_positions: FxHashMap::default(),
                frontiers: Vec::new(),
                notes: None,
                manifest: None,
            },
        }
    }

    /// Borrows the internal handover state.
    pub(crate) const fn state(&self) -> &HandoverState<S> {
        &self.inner
    }

    /// Mutably borrows the internal handover state.
    pub(crate) const fn state_mut(&mut self) -> &mut HandoverState<S> {
        &mut self.inner
    }

    /// Unwraps the internal handover state by value.
    pub(crate) fn into_state(self) -> HandoverState<S> {
        self.inner
    }

    /// Interns `path` in this worker's transfer world on first encounter and returns its ordinal.
    pub(crate) fn intern_path(
        &mut self,
        path: SourcePath<'_>,
    ) -> Result<FileId, ryo_table::TableError> {
        let owned = FilePath::from(path.as_ref().to_owned());
        if let Some(&existing) = self.inner.path_ids.get(&owned) {
            return Ok(existing);
        }
        let id = checked_file_id(Count::from(self.inner.paths.len()))?;
        self.inner.paths.push(owned.clone());
        let _prev = self.inner.path_ids.insert(owned, id);
        Ok(id)
    }

    /// Returns the number of committed non-silent file records in this handover.
    #[cfg(test)]
    pub(crate) fn record_count(&self) -> Count {
        Count::from(self.inner.records.len())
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

impl<'h, S> FileHandover<'h, S>
where
    S: Tables,
{
    /// Mutably borrows the internal file-intake state.
    pub(crate) const fn state_mut(&mut self) -> &mut FileHandoverState<'h, S> {
        &mut self.inner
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

impl<S> Drop for FileHandover<'_, S>
where
    S: Tables,
{
    fn drop(&mut self) {
        let state = &mut self.inner;
        if state.intake == IntakeState::Finalized {
            return;
        }
        let has_data = !state.blocks.is_empty()
            || !state.frontiers.is_empty()
            || state.notes.is_some()
            || state.manifest.is_some();
        if !has_data {
            return;
        }
        let Some(file) = state.file else {
            return;
        };
        let owner = state.handover.state_mut();
        owner.records.push(FileHandoverRecord {
            file,
            blocks: std::mem::take(&mut state.blocks),
            frontiers: std::mem::take(&mut state.frontiers),
            notes: state.notes.take(),
            manifest: state.manifest.take(),
        });
    }
}
