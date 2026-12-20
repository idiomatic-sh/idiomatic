//! Opaque `FrozenScan`, `ScanScratch`, and internal per-group worker state types.
use crate::answers::types::{AbsentWord, AnswerWordsIndex};
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, WordTranslationCache};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::BindingPlace;
use crate::scan::types::LanguageWalkSnapshot;
use crate::scan::types::OpenCounters;
use crate::scan::types::{FileLanguage, HostSource, ScanBinding, ScanVocabulary, SelectionNumber};
use crate::screen::types::{ScreenScratch, Screens};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::FileRelation;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::FrameColoring;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{Count, ReservedWords};
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{FileColumns, Presence};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One 64-bit word inside an [`UpfrontRelationIndex`] bitmask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpfrontMaskWord(pub u64);

/// Whether an [`UpfrontRelationIndex`] was precomputed during `share`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpfrontIndexState {
    /// Not precomputed (for manually constructed test groups); fall back to scanning `reads.filled`.
    #[default]
    Unindexed,
    /// Precomputed over every binding in the group during `share`.
    Built,
}

/// Precomputed per-binding bitmask over upfront-eligible non-semantic relations (`NodeTable`,
/// `absent_coverage`, `engine_kind`, `RowScope::Project`) for zero-allocation upfront collection.
#[derive(Clone, Debug, Default)]
pub struct UpfrontRelationIndex {
    /// Whether this index was precomputed during `share`.
    pub state: UpfrontIndexState,
    /// Sorted unique list of upfront-eligible relations referenced by this group.
    pub relations: Box<[Relation]>,
    /// Number of [`UpfrontMaskWord`] entries per dense binding ordinal (`0` when `relations` is empty).
    pub words_per_binding: Count,
    /// Flat row-major bitmask table indexed by `binding * words_per_binding + word_idx`.
    pub bits: Box<[UpfrontMaskWord]>,
}

/// Key identifying one compatible `(load, target)` group prepared during `share`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupKey {
    /// Load ordinal in `ScanInputs.loads`.
    pub load: Count,
    /// Target language or unclaimed marker.
    pub language: FileLanguage,
}

/// Cache key for interned per-file demand memoization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SelectionKey {
    /// Target language or unclaimed marker.
    pub(crate) language: FileLanguage,
    /// Dense selection ordinal.
    pub(crate) selection: SelectionNumber,
}

/// Worker-owned mutable line/column locator wrapper.
#[derive(Debug)]
pub(crate) struct WorkerLocator<L> {
    /// Concrete per-worker line/column locator.
    pub locator: L,
}

/// CSR slice offset into [`ReleaseSchedule::nodes`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ReleaseOffset(pub usize);

/// Dense binding turn index within a [`ReleaseSchedule`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ReleaseTurn(pub usize);

/// Precomputed static last-rule-turn node release schedule and liveness slot coloring for one
/// [`PreparedGroup`]. Maps each dense `BindingNumber` turn to the per-file `PlanNodeId`s whose
/// final consumer is that turn, and maps each active per-file node to a reusable physical slot.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReleaseSchedule {
    /// Flat list of per-file `PlanNodeId`s grouped by final consumer turn.
    pub nodes: Box<[PlanNodeId]>,
    /// CSR offsets of length `binding_count + 1` slicing `nodes` for each dense binding turn.
    pub offsets: Box<[ReleaseOffset]>,
    /// Deterministic O(N log N) linear-scan slot coloring for canonical binding order.
    pub coloring: FrameColoring,
}

/// Immutable prepared state for one `(load, target)` group shared across all workers.
#[derive(Debug)]
pub struct PreparedGroup {
    /// Bound programs and merged prepared operator graph for this group.
    pub(crate) bound: BoundPrograms,
    /// Shared immutable screens prepared for this group.
    pub(crate) screens: Screens,
    /// Frozen owner dictionary seeded with load words, unknown reasons, kinds, and screens.
    pub(crate) dictionary: FrozenDictionary,
    /// Reserved absent word ID from `Programs::absent_word`.
    pub(crate) absent: AbsentWord,
    /// Reserved unknown-reason word IDs in canonical order for this language.
    pub(crate) reserved_ids: Box<[TextId]>,
    /// Shared reserved symbol translations built against `dictionary` (`Arc`-backed, zero-copy).
    pub(crate) reserved: ReservedWords,
    /// Static kind words indexed by language `KindBits`.
    pub(crate) kind_words: WordSlice,
    /// Static fixed field words indexed by `FieldCode` (empty if per-file).
    pub(crate) fixed_field_words: WordSlice,
    /// Per-kind text carriage flags indexed by `KindBits`.
    pub(crate) text_kinds: Box<[TextCarriage]>,
    /// Static per-language walk metadata (expansion inclusion and absent coverage).
    pub(crate) walk: LanguageWalkSnapshot,
    /// Mapping from canonical call [`BindingPlace`] to per-group [`BindingNumber`].
    pub(crate) place_to_binding: FxHashMap<BindingPlace, BindingNumber>,
    /// Pre-rendered binding refusals for refused places in this group.
    pub(crate) refusals: FxHashMap<BindingPlace, BindingRefusal>,
    /// Canonical bindings in this group whose effective cut is `RuleCut::Split`.
    pub(crate) cut_places: FxHashSet<BindingPlace>,
    /// Deduplicated crossing output registry for unrestricted crossings in this group.
    pub(crate) crossings: CrossingRegistry,
    /// Per-binding bitmask over upfront-eligible non-semantic relations precomputed once during `share`.
    pub(crate) upfront_index: UpfrontRelationIndex,
    /// Static last-rule-turn node release schedule precomputed once during `share`.
    pub(crate) release_schedule: ReleaseSchedule,
    /// Number of requirement bindings prepared in this group.
    pub(crate) requirement_bindings: Count,
    /// Number of requirement programs inserted in this group.
    pub(crate) requirement_programs: Count,
}

/// One immutable host table materialized once during `ScanWorkers::share` and shared across
/// every worker without re-filling or copying cells.
#[derive(Debug)]
pub(crate) struct SharedHostTable<P> {
    /// Declared host relation schema.
    pub shape: Shape,
    /// Sendable packed table read in place by every worker via `Tables::population`.
    pub packed: P,
}

/// Shared host table map materialized once for one prepared `(load, language)` group.
#[derive(Debug)]
pub(crate) struct GroupSharedHosts<P>(
    /// Per-source shared host tables or cached refusals for this group.
    pub BTreeMap<HostSource, Result<SharedHostTable<P>, FileRefusal>>,
);

/// Per-group shared host tables and ungrouped host refusals materialized once during `share`.
#[derive(Debug)]
pub(crate) struct SharedHostTables<P> {
    /// Immutable packed host tables per prepared `(load, language)` group.
    pub groups: BTreeMap<GroupKey, Arc<GroupSharedHosts<P>>>,
    /// Refusals for host sources referenced only by ungrouped bindings.
    pub ungrouped_refusals: BTreeMap<HostSource, FileRefusal>,
}

/// Shared immutable call preparation produced by `ScanWorkers::share`, pairing [`FrozenScan`] with
/// once-materialized `SharedHostTables` lent across every worker.
pub struct SharedScan<'p, P> {
    /// Core frozen scan preparation borrowed by worker passes.
    pub(crate) frozen: FrozenScan<'p>,
    /// Host tables materialized once per load during `share`.
    pub(crate) host_tables: SharedHostTables<P>,
}

/// Prepared immutable groups keyed by `(load, target)` shared across all workers.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct PreparedGroups(pub BTreeMap<GroupKey, PreparedGroup>);

impl core::ops::Deref for PreparedGroups {
    type Target = BTreeMap<GroupKey, PreparedGroup>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for PreparedGroups {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<GroupKey, PreparedGroup>> for PreparedGroups {
    fn from(value: BTreeMap<GroupKey, PreparedGroup>) -> Self {
        Self(value)
    }
}

impl IntoIterator for PreparedGroups {
    type Item = (GroupKey, PreparedGroup);
    type IntoIter = std::collections::btree_map::IntoIter<GroupKey, PreparedGroup>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a PreparedGroups {
    type Item = (&'a GroupKey, &'a PreparedGroup);
    type IntoIter = std::collections::btree_map::Iter<'a, GroupKey, PreparedGroup>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Shared immutable call preparation produced by `ScanWorkers::share` and borrowed by every worker.
pub struct FrozenScan<'p> {
    /// Canonical call bindings indexed by [`BindingPlace`].
    pub(crate) bindings: &'p [ScanBinding],
    /// Linked language vocabularies indexed by `LanguageNumber`.
    pub(crate) vocabularies: Box<[&'p ScanVocabulary]>,
    /// Run-wide repository paths.
    pub(crate) paths: &'p [SourcePath<'p>],
    /// Captured static catalog metadata.
    pub(crate) catalog: CatalogSnapshot,
    /// Prepared immutable groups keyed by `(load, target)`.
    pub(crate) groups: PreparedGroups,
    /// Target languages declared in `ScanInputs::targets` (including zero-binding notes targets).
    pub(crate) target_languages: FxHashSet<FileLanguage>,
    /// Canonical bindings known to have a cross-file `RuleCut::Split` in any prepared group.
    pub(crate) cut_bindings: FxHashSet<BindingPlace>,
    /// Total preparation counters charged once across workers.
    pub(crate) open_counters: OpenCounters,
}

/// One initial refusal detected while resolving enabled bindings against prepared groups/hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InitialRefusal {
    /// Ordinal in `EnabledRules::rules`.
    pub rule_index: Count,
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Whether this binding is known to be a cross-file cut rule.
    pub is_cut: Presence,
    /// Recorded refusal.
    pub refusal: FileRefusal,
}

/// Cached per-selection file demand computed once per common selection or once per individual file.
#[derive(Clone, Debug)]
pub struct FileDemand {
    /// Whether at least one enabled binding can run on this file.
    pub(crate) has_plan: Presence,
    /// Whether any runnable binding is cut across files.
    pub(crate) has_cut: Presence,
    /// Distinct named schemas demanded by runnable bindings, in name order.
    pub(crate) named: Vec<&'static FileRelation>,
    /// Named schemas declared only by other languages, materialized as empty 0-row tables.
    pub(crate) absent_named: Vec<&'static FileRelation>,
    /// Whether any runnable binding or screen needs projected token words.
    pub(crate) needs_words: Presence,
    /// Whether any runnable binding or screen needs grammar fields.
    pub(crate) needs_fields: Presence,
    /// Whether any runnable binding uses syntax rendering or named relations.
    pub(crate) needs_native: Presence,
    /// Initial binding refusals for enabled bindings in enabled-rule order.
    pub(crate) initial_refusals: Vec<InitialRefusal>,
}

/// Per-group mutable worker state retained across files on one worker thread.
pub struct GroupWorkerState<S, Exec: RunServicePort<S>>
where
    S: Tables,
{
    /// Worker evaluator buffers bound to this group's merged `PreparedProgram` (boxed to keep
    /// `BTreeMap<GroupKey, GroupWorkerState>` leaf nodes small).
    pub(crate) buffers: Box<Exec>,
    /// Mutable run dictionary seeded from `PreparedGroup::dictionary`.
    pub(crate) dictionary: Dictionary,
    /// Reusable per-file fact cache sized to catalog length.
    pub(crate) fact_cache: FileFactCache<S>,
    /// Cached file-word to run-word translations for catalog fills.
    pub(crate) file_word_cache: WordTranslationCache,
    /// Cached named-word to run-word translations for named fills.
    pub(crate) named_word_cache: WordTranslationCache,
    /// Reserved symbol-to-run translations for this group.
    pub(crate) reserved: ReservedWords,
    /// Shared answer words for all rows published by this worker.
    pub(crate) answer_words: AnswerWordsIndex,
    /// Per-worker screening scratch (keeps the 4096-slot tagged text memo across files).
    pub(crate) screen_scratch: ScreenScratch,
    /// Whether this file visit interned ephemeral `filesystem.line` text into `dictionary`.
    pub(crate) lines_interned: Presence,
}

/// Worker-local lazy opener that materializes [`GroupWorkerState`] and attaches shared host
/// tables on the first visited file of each [`FileLanguage`].
pub(crate) struct LazyGroupOpener<'s, P> {
    /// Worker share passed to the store factory when opening buffers lazily for a visited language.
    pub share: WorkerShare,
    /// Shared host tables materialized once per load during `share_with_hosts`.
    pub shared_hosts: &'s SharedHostTables<P>,
    /// Deduplicated job-referenced host sources grouped by load ordinal.
    pub host_sources_by_load: BTreeMap<Count, Box<[HostSource]>>,
    /// Static catalog relation count for sizing [`FileFactCache`].
    pub rel_count: Count,
    /// Languages whose groups have already been opened on this worker.
    pub opened_languages: FxHashSet<FileLanguage>,
}

/// Core per-worker state independent of the concrete language worker type `W`.
pub struct ScanScratchCore<'s, S, L, Exec: RunServicePort<S>>
where
    S: Tables,
{
    /// Shared immutable call preparation.
    pub(crate) shared: &'s FrozenScan<'s>,
    /// Cloned per-worker line locator.
    pub(crate) locator: WorkerLocator<L>,
    /// Lightweight store handle used for read-only `ScreenFileServicePort::facts` lending.
    pub(crate) reader_store: S,
    /// Dedicated buffers holding job-referenced host tables attached lazily per visited language.
    pub(crate) host_buffers: Exec,
    /// Per-source host refusals for demand-time refusal lookup (no throwaway `Ok` tables kept).
    pub(crate) host_refusals: crate::demand::types::HostRefusals,
    /// Per-group owned host tables interned into each group's base dictionary (single owner, refcount 1).
    pub(crate) group_host_tables:
        BTreeMap<GroupKey, BTreeMap<HostSource, Result<S::Table, FileRefusal>>>,
    /// Shared empty host-table map borrowed when a group references no host tables.
    pub(crate) empty_hosts: BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Per-group mutable worker states (populated lazily per visited language in production).
    pub(crate) groups: BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
    /// Optional lazy group opener installed by `open_core_with_hosts`.
    pub(crate) lazy_opener: Option<LazyGroupOpener<'s, S::Packed>>,
    /// Reusable empty syntax tree for unclaimed files or failed reads.
    pub(crate) empty_tree: FileColumns,
    /// Reusable per-file symbol arena cleared at every file boundary.
    pub(crate) visit_symbols: Symbols,
    /// Reusable per-file field word buffer for non-fixed vocabularies.
    pub(crate) file_field_words: WordSlice,
    /// Reusable per-position token words buffer projected into run dictionary IDs.
    pub(crate) position_words: crate::scan::concepts::screening_pass::types::PositionWordBuffer,
    /// Last screening pass distinct pairs count (copied once per file into `ScanCounters`).
    pub(crate) last_distinct_pairs: Count,
    /// Last screening pass literal positions count (copied once per file into `ScanCounters`).
    pub(crate) last_literal_positions: Count,
    /// Setup counters returned by `open_counters()`.
    pub(crate) open_counters: OpenCounters,
}

/// Opaque per-worker state created by `ScanWorkers::open` and released by `close`.
pub struct ScanScratch<'s, S, L, W, I, Exec: RunServicePort<S>>
where
    S: Tables,
{
    /// Core worker state borrowed during visits and screening passes (`None` only while lent out).
    pub(crate) core: Option<ScanScratchCore<'s, S, L, Exec>>,
    /// Cached demands keyed by `(FileLanguage, SelectionNumber)`, borrowed without cloning.
    pub(crate) common_demands: crate::demand::types::FileDemandCache,
    /// Setup counters observed once after `open`.
    pub(crate) open_counters: OpenCounters,
    /// Opened per-language typed workers indexed by `LanguageNumber`.
    pub(crate) workers: Vec<Option<W>>,
    /// Measuring adapter retained to record `execute.close` on `WorkerState::close`.
    pub(crate) instruments: I,
}

/// Shared inputs for constructing a `FileVisitService`.
#[derive(Debug)]
pub struct FilePreparation<St, B, Sc> {
    /// Worker table factory.
    pub stores: St,
    /// Rule binder for the selected language.
    pub bind: B,
    /// Screen builder for the bound rules.
    pub prepare_screens: Sc,
}

/// Per-group indexing and catalog preparation bound at the worker root.
#[derive(Debug)]
pub struct GroupPreparation<Catalog, Indexer, Registrar> {
    /// Shared relation names and schemas.
    pub catalog: Catalog,
    /// Project the upfront fill indices.
    pub upfront: Indexer,
    /// Record cross-file bindings.
    pub registrar: Registrar,
}

/// Symbol, dictionary, and table vocabularies shared across workers.
#[derive(Debug)]
pub struct VocabularyResources<T, D, Tab> {
    /// Static declared and unknown symbol terms.
    pub terms: T,
    /// Dictionary factory.
    pub dictionaries: D,
    /// Table vocabulary selected by the edge.
    pub table: Tab,
}
