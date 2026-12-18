//! Shared per-file fact cache, `WordSlice`, `FileInputs`, `FileResources`, and `LentProvider`.
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, ExtentBounds, NamedEntry, WordTranslationCache,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::LanguageWalkSnapshot;
use crate::scan::types::PartialRead;
use crate::scan::types::{FileBytes, FileLanguage, HostSource};
use crate::screen::types::{Completeness, ParseRecovery, PositionWords};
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
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

/// Write-once append-only node for per-file partial and failure records.
#[derive(Debug)]
pub(super) struct AppendNode<T> {
    /// Stored record.
    pub(super) item: T,
    /// Subsequent record, if any.
    pub(super) next: OnceCell<Box<Self>>,
}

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

/// Borrowed or mutable view of the group's run dictionary for `ScreenFileServicePort`.
#[derive(Debug)]
pub enum RunWordsView<'a> {
    /// Immutable borrow when lazy fills are disabled (contents pass / no-lend).
    Borrowed(&'a Dictionary),
    /// Frozen base read independently of the mutable run suffix.
    Frozen(&'a FrozenDictionary),
    /// Exclusive borrow lent to `FileScreenReader` so lazy fills can intern words on demand.
    Mutable(&'a mut Dictionary),
}

/// Per-file relation cache shared across `ScreenFileServicePort` and `PlanInputs` so each relation
/// is filled whole at most once per file.
pub struct FileFactCache<S>
where
    S: Tables,
{
    /// One slot per catalog relation ordinal.
    pub(in crate::scan::concepts) slots: Vec<OnceCell<RelationSlot<S::Table>>>,
    /// Relations whose rows were read only in part in this file.
    pub(super) partial_relations: OnceCell<Box<AppendNode<Relation>>>,
    /// Full partial-read records accumulated for this file.
    pub(super) partials: OnceCell<Box<AppendNode<PartialRead>>>,
    /// Relations whose lazy first-use fill suffered a hard validation or provider failure.
    pub(super) lazy_failed_relations: OnceCell<Box<AppendNode<Relation>>>,
    /// Set if a lazy first-use fill failed validation or violated provider invariants.
    pub(super) lazy_failed: AtomicBool,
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

/// Scoped exclusive handles to the lent language provider and file dictionary, held only
/// during synchronous fill or render calls.
#[derive(Debug)]
pub struct LentProvider<'a, F> {
    /// Lent concrete fact source.
    pub facts: &'a mut F,
    /// Lent per-file catalog dictionary.
    pub file_words: &'a mut Dictionary,
    /// Producing language name for provider diagnostics.
    pub language: &'a LanguageName,
    /// Valid file extent bounds.
    pub bounds: ExtentBounds,
    /// Reserved symbol-to-run translations for this language.
    pub reserved: &'a ReservedWords,
    /// Worker word translation cache shared across fills of this file.
    pub word_cache: &'a mut WordTranslationCache,
}

/// Whether a language model loan is available for lazy fills and rendering.
#[derive(Debug)]
pub enum ProviderLoan<'a, F> {
    /// Language model lent for this claimed file.
    Lent(LentProvider<'a, F>),
    /// No language loan (unclaimed file, failed read, or contents-only pass).
    Absent,
}

/// Optional write-once slot capturing typed [`FileRefusal`] across `OperatorFault`.
#[derive(Clone, Copy, Debug)]
pub enum RefusalSlot<'a> {
    /// Callers ignore the typed refusal detail beyond the `OperatorFault` summary.
    Ignored,
    /// Capture the first refusal into the caller's write-once cell.
    Capture(&'a OnceCell<FileRefusal>),
}

/// Read-only metadata and borrowed per-file tables exposed to both `ScreenFileServicePort` and `PlanInputs`.
#[derive(Debug)]
pub struct FileInputs<'a, S>
where
    S: Tables,
{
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
    /// Projected per-position token words (`NotProjected` when omitted).
    pub position_words: PositionWords<'a>,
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
    /// Shared per-file catalog relation cache.
    pub cache: &'a FileFactCache<S>,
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
    /// Write-once slot capturing typed `FileRefusal` across the `OperatorFault` boundary.
    pub refusal_out: RefusalSlot<'a>,
    /// Static per-language walk metadata (expansion inclusion and absent coverage).
    pub walk: &'a LanguageWalkSnapshot,
    /// Language classification of the visited file (`Unclaimed` vs `Claimed`).
    pub file_language: FileLanguage,
}

/// Worker-side resources view owning the mutable run dictionary for operator evaluation and
/// constructing step-scoped syntax renderers.
#[derive(Debug)]
pub struct FileResources<'a> {
    /// Mutable run dictionary owned/lent exclusively through `FileResourcesReader`.
    pub symbols: &'a mut Dictionary,
    /// Run-wide repository paths for file cell path lookup and capture paths.
    pub paths: &'a [SourcePath<'a>],
    /// Reserved absent word ID in `symbols`.
    pub absent: TextId,
    /// Open file raw bytes.
    pub source: FileBytes<'a>,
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

/// Paired plan input reader and resource handle sharing one file evaluation loan.
#[derive(Debug)]
pub struct FileEvalParts<Plan, Resources> {
    /// Plan input reader for operator evaluation.
    pub plan: Plan,
    /// Render and dictionary resources sharing the same file loan.
    pub resources: Resources,
}

/// Borrowed state held during a single file screening pass.
pub(super) struct FileScreenState<'a, 'f, S, F, W>
where
    S: Tables,
{
    /// Store selected for read-only lending.
    pub(super) reader_store: &'a S,
    /// Write buffer borrowed for lazy first-use fills.
    pub(super) buffers: RefCell<W>,
    /// Immutable per-file inputs.
    pub(super) data: FileInputs<'a, S>,
    /// Immutable run dictionary when lazy fills are disabled.
    pub(super) borrowed_words: Option<&'a Dictionary>,
    /// Frozen run dictionary when reading only the base layer.
    pub(super) frozen_words: Option<&'a FrozenDictionary>,
    /// Mutable run dictionary for lazy fills on `&self`.
    pub(super) mutable_words: Option<RefCell<&'a mut Dictionary>>,
    /// Optional lent provider for lazy fills on `&self`.
    pub(super) provider: Option<RefCell<LentProvider<'f, F>>>,
}

/// Borrowed file inputs, resources, and optional provider loan held for one rule evaluation.
pub(super) struct FileEvalState<'a, 'f, S, F>
where
    S: Tables,
{
    /// Immutable per-file plan inputs.
    pub(super) data: FileInputs<'a, S>,
    /// Mutable run dictionary and path table for operator resources.
    pub(super) resources: FileResources<'a>,
    /// Optional language provider shared between lazy plan fills and syntax rendering.
    pub(super) provider: Option<RefCell<LentProvider<'f, F>>>,
}

/// Scoped plan input reader state borrowed from an evaluation session.
pub(super) struct FilePlanState<'a, 'f, S, F>
where
    S: Tables,
{
    /// Immutable per-file plan inputs.
    pub(super) data: &'a FileInputs<'a, S>,
    /// Shared optional language provider borrowed from the parent session.
    pub(super) provider: Option<&'a RefCell<LentProvider<'f, F>>>,
    /// Catalog relations demanded through `PlanInputs::fill` or `PlanInputs::facts`.
    pub(super) demanded_catalog: OnceCell<Box<AppendNode<Relation>>>,
}

/// Scoped render and dictionary resource state borrowed from an evaluation session.
pub(super) struct FileResourcesState<'a, 'f, F> {
    /// Mutable run dictionary owned/lent exclusively through this handle.
    pub(super) symbols: &'a mut Dictionary,
    /// Run-wide repository paths for file cell path lookup and capture paths.
    pub(super) paths: &'a [SourcePath<'a>],
    /// Reserved absent word ID in `symbols`.
    pub(super) absent: TextId,
    /// Open file raw bytes.
    pub(super) source: FileBytes<'a>,
    /// Shared optional language provider borrowed from the parent session.
    pub(super) provider: Option<&'a RefCell<LentProvider<'f, F>>>,
}
