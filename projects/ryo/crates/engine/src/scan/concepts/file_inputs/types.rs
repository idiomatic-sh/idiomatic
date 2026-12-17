//! Shared per-file fact cache, `WordSlice`, `FileInputsReader`, and `FileResourcesReader`.
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, LanguageWalkSnapshot, NamedEntry, WordTranslationCache,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::PartialRead;
use crate::scan::types::{FileBytes, FileLanguage, HostSource};
use crate::screen::types::{Completeness, ParseRecovery};

use ryo_language::author::types::SourcePath;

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
pub enum FillTiming {
    /// Up-front fill performed during the screening pass.
    Eager,
    /// Deferred fill triggered lazily during checks or operator evaluation.
    Lazy,
}

/// Whether any lazy first-use fill failed or produced incomplete output on the active file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyFillState {
    /// Every lazy fill succeeded completely (or none ran).
    Clean,
    /// At least one lazy fill failed, returned partial, or returned `NotYetRead`.
    Failed,
}

/// Whether a catalog relation has been recorded as partial on the active file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationCoverage {
    /// No partial read recorded for this relation.
    Complete,
    /// At least one partial read recorded for this relation.
    Partial,
}

/// Owned or static slice of dictionary `CellWord` handles for static kind/field vocabularies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordSlice(pub Cow<'static, [CellWord]>);

/// Cached outcome for one catalog relation slot within a single visited file.
#[derive(Debug)]
pub enum RelationSlot<T> {
    /// Relation was filled whole and validated.
    Table(T),
    /// Relation was refused or failed validation.
    Refused(FileRefusal),
    /// Relation was refused by the language and materialized as an empty 0-row table.
    Absent(T),
}

/// Borrowed or interior-mutable view of the group's run dictionary for `ScreenFileServicePort`.
#[derive(Debug)]
pub enum RunWordsView<'a> {
    /// Immutable borrow when lazy fills are disabled (contents pass / no-lend).
    Borrowed(&'a Dictionary),
    /// Frozen base read independently of the mutable run suffix.
    Frozen(&'a FrozenDictionary),
    /// Interior-mutable borrow shared with lazy fills triggered during `ScreenFileServicePort::facts`.
    Lazy(&'a RefCell<&'a mut Dictionary>),
}

/// Per-file relation cache shared across `ScreenFileServicePort` and `PlanInputs` so each relation is filled
/// whole at most once per file.
pub struct FileFactCache<S>
where
    S: Tables,
{
    /// One slot per catalog relation ordinal.
    pub(in crate::scan::concepts) slots: Vec<OnceCell<RelationSlot<S::Table>>>,
    /// Relations whose rows were read only in part in this file.
    pub(super) partial_relations: RefCell<Vec<Relation>>,
    /// Full partial-read records accumulated for this file.
    pub(super) partials: RefCell<Vec<PartialRead>>,
    /// Relations whose lazy first-use fill suffered a hard validation or provider failure.
    pub(super) lazy_failed_relations: RefCell<Vec<Relation>>,
    /// Set if a lazy first-use fill failed validation or violated provider invariants.
    pub(super) lazy_state: Cell<LazyFillState>,
}

/// Bundled read-only parameters for [`super::interface::CatalogFillServicePort::fill_catalog_relation`].
#[derive(Debug)]
pub struct CatalogFillRequest<'a, S>
where
    S: Tables,
{
    /// Captured catalog metadata snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Target catalog relation.
    pub relation: Relation,
    /// Requested fill demand.
    pub demand: &'a Demand,
    /// Shared per-file fact cache.
    pub facts: &'a FileFactCache<S>,
    /// Whether this fill is eager or lazy.
    pub timing: FillTiming,
}

/// Scoped interior-mutable handles to the lent language provider and file dictionary, held only
/// during synchronous fill or render calls.
#[derive(Debug)]
pub struct LentProvider<'a, 'f, F> {
    /// Lent concrete fact source.
    pub(crate) facts: &'a RefCell<&'f mut F>,
    /// Lent per-file catalog dictionary.
    pub(crate) file_words: &'a RefCell<&'f mut Dictionary>,
    /// Producing language name for provider diagnostics.
    pub(crate) language: &'a LanguageName,
    /// Valid file extent bounds.
    pub(crate) bounds: ExtentBounds,
    /// Reserved symbol-to-run translations for this language.
    pub(crate) reserved: &'a ReservedWords,
    /// Worker word translation cache shared across fills of this file.
    pub(crate) word_cache: &'a RefCell<WordTranslationCache>,
}

/// Read-only metadata and borrowed per-file tables exposed to both `ScreenFileServicePort` and `PlanInputs`.
#[derive(Debug)]
pub struct FileInputs<'a, 'f, S, F, W = ()>
where
    S: Tables,
{
    /// Visited file identifier.
    pub(crate) file: FileId,
    /// Repository-relative file path.
    pub(crate) path: SourcePath<'a>,
    /// Raw file source bytes.
    pub(crate) source: FileBytes<'a>,
    /// Finished file syntax tree.
    pub(crate) tree: &'a FileColumns,
    /// Parse recovery status for checks screening.
    pub(crate) parse: ParseRecovery,
    /// Projection completeness flags for contents screening.
    pub(crate) completeness: Completeness,
    /// Projected per-position token words (empty when not projected).
    pub(crate) position_words: Option<&'a [TextId]>,
    /// Static grammar kind words indexed by `KindBits`.
    pub(crate) kind_words: &'a [CellWord],
    /// Grammar field words (fixed or per-file).
    pub(crate) field_words: FieldWords<'a>,
    /// Per-kind text carriage policy.
    pub(crate) text_kinds: &'a [TextCarriage],
    /// Bound programs for input classification.
    pub(crate) bound: &'a BoundPrograms,
    /// Captured static relation catalog snapshot.
    pub(crate) catalog: &'a CatalogSnapshot,
    /// Shared per-file catalog relation cache.
    pub(crate) cache: &'a FileFactCache<S>,
    /// Optional lent provider for claimed files with available reads.
    pub(crate) provider: Option<LentProvider<'a, 'f, F>>,
    /// Host tables populated at worker open for the active group, keyed by [`HostSource`].
    pub(crate) hosted: &'a BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Host sources bound to the active rule, resolving each [`ryo_operators::prepare::types::HostedNumber`] to its supplier.
    pub(crate) binding_hosted: &'a [HostSource],
    /// Language-declared named tables read for this file.
    pub(crate) named_tables: &'a [NamedEntry<S::Table>],
    /// Per-schema named relation errors.
    pub(crate) named_errors: &'a [NamedEntry<FileRefusal>],
    /// Project tables populated for the active binding's layout.
    pub(crate) project_tables: &'a [NamedEntry<S::Table>],
    /// Borrowed or interior-mutable run dictionary view for `ScreenFileServicePort::find` and `word_text`.
    pub(crate) run_words_view: RunWordsView<'a>,
    /// Scoped mutable handles for lazy fills triggered inside `ScreenFileServicePort::facts`.
    pub(crate) lazy_buffers: Option<&'a RefCell<W>>,
    /// Optional out-slot capturing typed `FileRefusal` across the `OperatorFault` boundary.
    pub(crate) refusal_out: Option<&'a RefCell<Option<FileRefusal>>>,
    /// Static per-language walk metadata (expansion inclusion and absent coverage).
    pub(crate) walk: &'a LanguageWalkSnapshot,
    /// Language classification of the visited file (`Unclaimed` vs `Claimed`).
    pub(crate) file_language: FileLanguage,
    /// Catalog relations actually demanded through `PlanInputs::fill` or `PlanInputs::facts`.
    pub(crate) demanded_catalog: RefCell<Vec<Relation>>,
}

/// Worker-side resources view owning the mutable run dictionary for operator evaluation and
/// constructing step-scoped syntax renderers.
#[derive(Debug)]
pub struct FileResources<'a, 'f, F> {
    /// Mutable run dictionary owned/lent exclusively through `FileResourcesReader`.
    pub(crate) symbols: &'a mut Dictionary,
    /// Run-wide repository paths for file cell path lookup and capture paths.
    pub(crate) paths: &'a [SourcePath<'a>],
    /// Reserved absent word ID in `symbols`.
    pub(crate) absent: TextId,
    /// Open file raw bytes.
    pub(crate) source: FileBytes<'a>,
    /// Optional scoped provider borrow for `RenderRows`.
    pub(crate) facts: Option<&'a RefCell<&'f mut F>>,
    /// Optional scoped file dictionary borrow for `RenderRows`.
    pub(crate) file_words: Option<&'a RefCell<&'f mut Dictionary>>,
}

/// The catalog relations with a hard failure in the current file.
#[derive(Debug)]
pub(crate) struct FailedRelations(pub Vec<Relation>);

/// An unfilled slot whose declared inputs permit a worker fill.
pub(super) struct FillTarget<'a, T> {
    /// Catalog relation used to resolve demand.
    pub relation: Relation,
    /// Slot reserved for this file’s table or refusal.
    pub slot: &'a OnceCell<RelationSlot<T>>,
}
