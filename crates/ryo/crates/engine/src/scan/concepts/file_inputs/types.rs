//! Shared per-file fact cache, `WordSlice`, `FileInputs`, `FileResources`, and `StepRenderer`.

use crate::scan::concepts::file_relations::types::{ExtentBounds, WordTranslationCache};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use crate::screen::types::{Completeness, ParseRecovery};
use rustc_hash::FxHashMap;
use ryo_language::{FactSource, FillCompleteness, SourcePath, WalkEngine};
use ryo_operators::{FieldWords, FileBuffers, TextCarriage};
use ryo_programs::BoundPrograms;
use ryo_relations::{Catalog, FileId, LanguageName, Relation, RelationName};
use ryo_symbols::{Dictionary, TextId};
use ryo_table::{CellWord, Count, ReservedWords, Tables};
use ryo_tree::FileTree;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};

/// Whether a fill runs eagerly between screening passes or lazily on first use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FillTiming {
    /// Up-front fill performed during the screening pass.
    Eager,
    /// Deferred fill triggered lazily during checks or operator evaluation.
    Lazy,
}

/// Whether any lazy first-use fill failed or produced incomplete output on the active file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LazyFillState {
    /// Every lazy fill succeeded completely (or none ran).
    Clean,
    /// At least one lazy fill failed, returned partial, or returned `NotYetRead`.
    Failed,
}

/// Whether a catalog relation has been recorded as partial on the active file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelationCoverage {
    /// No partial read recorded for this relation.
    Complete,
    /// At least one partial read recorded for this relation.
    Partial,
}

/// Owned or static slice of dictionary `CellWord` handles for static kind/field vocabularies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WordSlice(Cow<'static, [CellWord]>);

impl WordSlice {
    /// Builds a vocabulary slice from interned dictionary `TextId`s.
    #[must_use = "Keep the WordSlice to lend kind or field words to operators and screen."]
    pub(crate) fn from_ids(ids: impl IntoIterator<Item = TextId>) -> Self {
        Self(Cow::Owned(
            ids.into_iter()
                .map(|id| CellWord::from(u64::from(u32::from(id))))
                .collect(),
        ))
    }

    /// Borrows the underlying slice of vocabulary words.
    #[inline]
    #[must_use = "Pass the vocabulary word slice to Bind, PlanInputs, or ScreenFile."]
    pub(crate) fn as_slice(&self) -> &[CellWord] {
        self.0.as_ref()
    }
}

/// Cached outcome for one catalog relation slot within a single visited file.
#[derive(Debug)]
pub(crate) enum RelationSlot<T> {
    /// Relation was filled whole and validated.
    Table(T),
    /// Relation was refused or failed validation.
    Refused(FileRefusal),
    /// Relation was refused by the language and materialized as an empty 0-row table.
    Absent(T),
}

/// Borrowed or interior-mutable view of the group's run dictionary for `ScreenFile`.
pub(crate) enum RunWordsView<'a> {
    /// Immutable borrow when lazy fills are disabled (contents pass / no-lend).
    Borrowed(&'a Dictionary),
    /// Interior-mutable borrow shared with lazy fills triggered during `ScreenFile::facts`.
    Lazy(&'a RefCell<&'a mut Dictionary>),
}

/// Per-file relation cache shared across `ScreenFile` and `PlanInputs` so each relation is filled
/// whole at most once per file.
#[derive(Debug)]
pub(crate) struct FileFactCache<S>
where
    S: Tables,
{
    /// One slot per catalog relation ordinal.
    slots: Vec<OnceCell<RelationSlot<S::Table>>>,
    /// Relations whose rows were read only in part in this file.
    partial_relations: RefCell<Vec<Relation>>,
    /// Full partial-read records accumulated for this file.
    partials: RefCell<Vec<PartialRead>>,
    /// Relations whose lazy first-use fill suffered a hard validation or provider failure.
    lazy_failed_relations: RefCell<Vec<Relation>>,
    /// Set if a lazy first-use fill failed validation or violated provider invariants.
    lazy_state: Cell<LazyFillState>,
    /// Whether this file allows lazy first-use fills (`Complete` allows lazy fills).
    completeness: FillCompleteness,
}

impl<S> FileFactCache<S>
where
    S: Tables,
{
    /// Creates an empty cache sized to `relation_count` catalog slots.
    #[must_use = "Keep the FileFactCache for the duration of one file visit."]
    pub(crate) fn new(relation_count: Count, completeness: FillCompleteness) -> Self {
        Self {
            slots: core::iter::repeat_with(OnceCell::new)
                .take(usize::from(relation_count))
                .collect(),
            partial_relations: RefCell::new(Vec::new()),
            partials: RefCell::new(Vec::new()),
            lazy_failed_relations: RefCell::new(Vec::new()),
            lazy_state: Cell::new(LazyFillState::Clean),
            completeness,
        }
    }

    /// Borrows the slot cell for catalog ordinal `ordinal`.
    pub(crate) fn slot(&self, ordinal: Count) -> Option<&OnceCell<RelationSlot<S::Table>>> {
        self.slots.get(usize::from(ordinal))
    }

    /// Records a catalog partial read for this file.
    pub(crate) fn record_partial(&self, relation: Relation, partial: PartialRead) {
        let mut rels = self.partial_relations.borrow_mut();
        if !rels.contains(&relation) {
            rels.push(relation);
        }
        self.partials.borrow_mut().push(partial);
    }

    /// Records a hard lazy fill failure for `relation`.
    pub(crate) fn record_lazy_failure(&self, relation: Relation) {
        let mut failed = self.lazy_failed_relations.borrow_mut();
        if !failed.contains(&relation) {
            failed.push(relation);
        }
        self.lazy_state.set(LazyFillState::Failed);
    }

    /// Returns a snapshot of relations that suffered a hard lazy fill failure on this file.
    #[must_use = "Scope IncompleteFill refusals to rules reading the failed lazy relations."]
    pub(crate) fn lazy_failed_snapshot(&self) -> Vec<Relation> {
        self.lazy_failed_relations.borrow().clone()
    }

    /// Reports whether any hard lazy fill failed on this file.
    #[must_use = "Fail affected job slots when a lazy fill did not complete."]
    pub(crate) fn lazy_state(&self) -> LazyFillState {
        self.lazy_state.get()
    }

    /// Reports whether lazy first-use fills are permitted on this file.
    #[must_use = "Check completeness before invoking FactSource::fill lazily."]
    pub(crate) const fn fill_completeness(&self) -> FillCompleteness {
        self.completeness
    }

    /// Returns a cloned snapshot of all recorded partial reads.
    #[must_use = "Attach recorded partial reads to dependent rule outcomes."]
    pub(crate) fn partials_snapshot(&self) -> Vec<PartialRead> {
        self.partials.borrow().clone()
    }

    /// Checks whether `relation` has been recorded as partial.
    #[must_use = "Avoid skipping or certifying on partial relations."]
    pub(crate) fn coverage(&self, relation: Relation) -> RelationCoverage {
        if self.partial_relations.borrow().contains(&relation) {
            RelationCoverage::Partial
        } else {
            RelationCoverage::Complete
        }
    }

    /// Releases every cached table handle back to `buffers` at file end.
    pub(crate) fn release_all(&mut self, buffers: &mut FileBuffers<S>) {
        for cell in &mut self.slots {
            if let Some(RelationSlot::Table(table) | RelationSlot::Absent(table)) = cell.take() {
                ryo_operators::run::service::release(buffers, table);
            }
        }
        self.partial_relations.borrow_mut().clear();
        self.partials.borrow_mut().clear();
        self.lazy_failed_relations.borrow_mut().clear();
        self.lazy_state.set(LazyFillState::Clean);
    }
}

/// Scoped interior-mutable handles to the lent language provider and file dictionary, held only
/// during synchronous fill or render calls.
pub(crate) struct LentProvider<'a, 'f, F>
where
    F: FactSource + ?Sized,
{
    /// Lent concrete fact source.
    pub facts: &'a RefCell<&'f mut F>,
    /// Lent per-file catalog dictionary.
    pub file_words: &'a RefCell<&'f mut Dictionary>,
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Valid file extent bounds.
    pub bounds: ExtentBounds,
    /// Reserved symbol-to-run translations for this language.
    pub reserved: &'a ReservedWords,
    /// Worker word translation cache shared across fills of this file.
    pub word_cache: &'a RefCell<WordTranslationCache>,
}

/// Read-only metadata and borrowed per-file tables exposed to both `ScreenFile` and `PlanInputs`.
pub(crate) struct FileInputs<'a, 'f, S, F, Cat>
where
    S: Tables,
    F: FactSource + ?Sized,
    Cat: Catalog,
{
    /// Visited file identifier.
    pub file: FileId,
    /// Repository-relative file path.
    pub path: SourcePath<'a>,
    /// Raw file source bytes.
    pub source: FileBytes<'a>,
    /// Finished file syntax tree.
    pub tree: &'a FileTree,
    /// Parse recovery status for checks screening.
    pub parse: ParseRecovery,
    /// Projection completeness flags for contents screening.
    pub completeness: Completeness,
    /// Projected per-position token words (empty when not projected).
    pub position_words: Option<&'a [TextId]>,
    /// Static grammar kind words indexed by `KindBits`.
    pub kind_words: &'a [CellWord],
    /// Grammar field words (fixed or per-file).
    pub field_words: FieldWords<'a>,
    /// Per-kind text carriage policy.
    pub text_kinds: &'a [TextCarriage],
    /// Bound programs for input classification.
    pub bound: &'a BoundPrograms,
    /// Injected relation catalog.
    pub catalog: &'a Cat,
    /// Lightweight store handle used for read-only `ScreenFile::facts` lending.
    pub reader_store: &'a S,
    /// Shared per-file catalog relation cache.
    pub cache: &'a FileFactCache<S>,
    /// Optional lent provider for claimed files with available reads.
    pub provider: Option<LentProvider<'a, 'f, F>>,
    /// Host tables populated at worker open, indexed by `HostedNumber`.
    pub hosted: &'a FxHashMap<ryo_operators::HostedNumber, Result<S::Table, FileRefusal>>,
    /// Language-declared named tables read for this file.
    pub named_tables: &'a FxHashMap<RelationName, S::Table>,
    /// Per-schema named relation errors.
    pub named_errors: &'a FxHashMap<RelationName, FileRefusal>,
    /// Project tables populated for the active binding's layout.
    pub project_tables: &'a FxHashMap<RelationName, S::Table>,
    /// Partial catalog relations snapshot for `ScreenFile::read_in_part`.
    pub partial_snapshot: &'a [Relation],
    /// Borrowed or interior-mutable run dictionary view for `ScreenFile::find` and `test_text`.
    pub run_words_view: RunWordsView<'a>,
    /// Scoped mutable handles for lazy fills triggered inside `ScreenFile::facts`.
    pub lazy_buffers: Option<&'a RefCell<&'a mut FileBuffers<S>>>,
    /// Optional out-slot capturing typed `FileRefusal` across the `OperatorFault` boundary.
    pub refusal_out: Option<&'a RefCell<Option<FileRefusal>>>,
    /// Active language walk engine for expansion and coverage queries (None for unclaimed files).
    pub walk: Option<&'a dyn WalkEngine>,
}

/// Worker-side resources view owning the mutable run dictionary for operator evaluation and
/// constructing step-scoped syntax renderers.
pub(crate) struct FileResources<'a, 'f, F>
where
    F: FactSource + ?Sized,
{
    /// Mutable run dictionary owned/lent exclusively through `FileResources`.
    pub symbols: &'a mut Dictionary,
    /// Run-wide repository paths for file cell path lookup and capture paths.
    pub paths: &'a [SourcePath<'a>],
    /// Reserved absent word ID in `symbols`.
    pub absent: TextId,
    /// Open file raw bytes.
    pub source: FileBytes<'a>,
    /// Optional scoped provider borrow for `RenderRows`.
    pub facts: Option<&'a RefCell<&'f mut F>>,
    /// Optional scoped file dictionary borrow for `RenderRows`.
    pub file_words: Option<&'a RefCell<&'f mut Dictionary>>,
}

/// Step-scoped syntax renderer returned by `FileResources::renderer`.
pub(crate) struct StepRenderer<'a, 'f, F>
where
    F: FactSource + ?Sized,
{
    /// Disjoint mutable borrow of the run dictionary for spelling translation.
    pub run_words: &'a mut Dictionary,
    /// Scoped borrow of the concrete `FactSource`.
    pub facts: Option<&'a RefCell<&'f mut F>>,
    /// Scoped borrow of the file dictionary used by `FactSource::render`.
    pub file_words: Option<&'a RefCell<&'f mut Dictionary>>,
}
