//! Shared per-file fact cache, `WordSlice`, `FileInputsReader`, and `FileResourcesReader`.
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, NamedEntry, WordTranslationCache,
};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, FileLanguage, HostSource};
use crate::screen::types::{Completeness, ParseRecovery};
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::prepare::types::Demand;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::run::types::TraversalFieldWords as FieldWords;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::types::{CellWord, ReservedWords};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::FileColumns;
use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;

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
pub(crate) struct WordSlice(pub Cow<'static, [CellWord]>);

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

/// Borrowed or interior-mutable view of the group's run dictionary for `ScreenFileServicePort`.
pub(crate) enum RunWordsView<'a> {
    /// Immutable borrow when lazy fills are disabled (contents pass / no-lend).
    Borrowed(&'a Dictionary),
    /// Frozen base read independently of the mutable run suffix.
    Frozen(&'a FrozenDictionary),
    /// Interior-mutable borrow shared with lazy fills triggered during `ScreenFileServicePort::facts`.
    Lazy(&'a RefCell<&'a mut Dictionary>),
}

/// Per-file relation cache shared across `ScreenFileServicePort` and `PlanInputs` so each relation is filled
/// whole at most once per file.
#[derive(Debug)]
pub(crate) struct FileFactCache<S>
where
    S: Tables,
{
    /// One slot per catalog relation ordinal.
    pub slots: Vec<OnceCell<RelationSlot<S::Table>>>,
    /// Relations whose rows were read only in part in this file.
    pub partial_relations: RefCell<Vec<Relation>>,
    /// Full partial-read records accumulated for this file.
    pub partials: RefCell<Vec<PartialRead>>,
    /// Relations whose lazy first-use fill suffered a hard validation or provider failure.
    pub lazy_failed_relations: RefCell<Vec<Relation>>,
    /// Set if a lazy first-use fill failed validation or violated provider invariants.
    pub lazy_state: Cell<LazyFillState>,
}

/// Bundled read-only parameters for [`super::service::CatalogWords::fill_catalog_relation`].
pub(crate) struct CatalogFillRequest<'a, 'f, S, F>
where
    S: Tables,
{
    /// Captured catalog metadata snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Target catalog relation.
    pub relation: Relation,
    /// Requested fill demand.
    pub demand: &'a Demand,
    /// Lent provider handles.
    pub provider: &'a LentProvider<'a, 'f, F>,
    /// Shared per-file fact cache.
    pub facts: &'a FileFactCache<S>,
    /// Whether this fill is eager or lazy.
    pub timing: FillTiming,
}

/// Scoped interior-mutable handles to the lent language provider and file dictionary, held only
/// during synchronous fill or render calls.
pub(crate) struct LentProvider<'a, 'f, F> {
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

/// Read-only metadata and borrowed per-file tables exposed to both `ScreenFileServicePort` and `PlanInputs`.
pub(crate) struct FileInputsReader<'a, 'f, S, F, Words, W = ()>
where
    S: Tables,
    F: FactAccess,
{
    /// Translate and resolve catalog word values.
    pub catalog_words: &'a Words,
    /// Visited file identifier.
    pub file: FileId,
    /// Repository-relative file path.
    pub path: SourcePath<'a>,
    /// Raw file source bytes.
    pub source: FileBytes<'a>,
    /// Finished file syntax tree.
    pub tree: &'a FileColumns,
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
    /// Captured static relation catalog snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Lightweight store handle used for read-only `ScreenFileServicePort::facts` lending.
    pub reader_store: &'a S,
    /// Shared per-file catalog relation cache.
    pub cache: &'a FileFactCache<S>,
    /// Optional lent provider for claimed files with available reads.
    pub provider: Option<LentProvider<'a, 'f, F>>,
    /// Host tables populated at worker open for the active group, keyed by [`HostSource`].
    pub hosted: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Host sources bound to the active rule, resolving each [`ryo_operators::prepare::types::HostedNumber`] to its supplier.
    pub binding_hosted: &'a [HostSource],
    /// Language-declared named tables read for this file.
    pub named_tables: &'a [NamedEntry<S::Table>],
    /// Per-schema named relation errors.
    pub named_errors: &'a [NamedEntry<FileRefusal>],
    /// Project tables populated for the active binding's layout.
    pub project_tables: &'a [NamedEntry<S::Table>],
    /// Borrowed or interior-mutable run dictionary view for `ScreenFileServicePort::find` and `word_text`.
    pub run_words_view: RunWordsView<'a>,
    /// Scoped mutable handles for lazy fills triggered inside `ScreenFileServicePort::facts`.
    pub lazy_buffers: Option<&'a RefCell<W>>,
    /// Optional out-slot capturing typed `FileRefusal` across the `OperatorFault` boundary.
    pub refusal_out: Option<&'a RefCell<Option<FileRefusal>>>,
    /// Static per-language walk metadata (expansion inclusion and absent coverage).
    pub walk: &'a LanguageWalkSnapshot,
    /// Language classification of the visited file (`Unclaimed` vs `Claimed`).
    pub file_language: FileLanguage,
    /// Catalog relations actually demanded through `PlanInputs::fill` or `PlanInputs::facts`.
    pub demanded_catalog: RefCell<Vec<Relation>>,
}

/// Worker-side resources view owning the mutable run dictionary for operator evaluation and
/// constructing step-scoped syntax renderers.
pub(crate) struct FileResourcesReader<'a, 'f, F, I> {
    /// Worker word operations.
    pub dictionaries: &'a I,
    /// Mutable run dictionary owned/lent exclusively through `FileResourcesReader`.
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
