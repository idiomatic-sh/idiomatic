//! Opaque `FrozenScan`, `ScanScratch`, and internal per-group worker state types.

use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::WordTranslationCache;
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{FileLanguage, HostSource, ScanBinding, ScanLanguage, SelectionNumber};
use crate::screen::types::{ScreenScratch, Screens};
use core::fmt;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{FileRelation, SourcePath, Symbols};
use ryo_operators::{FileBuffers, HostedNumber, TextCarriage};
use ryo_plan::BindingNumber;
use ryo_programs::BoundPrograms;
use ryo_relations::{Catalog, FactForm, NodeExtent, Relation, TreeReading};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{Count, ReservedWords, Tables};
use ryo_tree::{FileTree, Locate, Presence};
use std::collections::BTreeMap;

/// Key identifying one compatible `(load, target)` group prepared during `share`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct GroupKey {
    /// Load ordinal in `ScanInputs.loads`.
    pub load: Count,
    /// Target language or unclaimed marker.
    pub language: FileLanguage,
}

/// Cache key for [`Selection::Common`] per-file demand memoization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SelectionKey {
    /// Target language or unclaimed marker.
    pub language: FileLanguage,
    /// Dense selection ordinal.
    pub selection: SelectionNumber,
}

/// Snapshot of static catalog metadata captured during `share` from the injected `Catalog`.
#[derive(Clone, Debug)]
pub(crate) struct CatalogSnapshot {
    /// Every catalog relation in declaration order.
    pub all: &'static [Relation],
    /// Own-tree node relation (`syntax-tree`), discovered via metadata without naming variants.
    pub syntax_tree: Option<Relation>,
}

impl CatalogSnapshot {
    /// Captures catalog metadata once at owner preparation time.
    #[must_use = "Store CatalogSnapshot in FrozenScanState for worker screening and fills."]
    pub(crate) fn capture<Cat>(catalog: &Cat) -> Self
    where
        Cat: Catalog,
    {
        let all = catalog.all();
        let mut syntax_tree = None;
        for &rel in all {
            let form = catalog.fact_form(rel);
            let reading = catalog.tree_reading(rel);
            if syntax_tree.is_none()
                && reading == TreeReading::Nodes
                && form == FactForm::NodeTable(NodeExtent::Own)
            {
                syntax_tree = Some(rel);
            }
        }
        Self { all, syntax_tree }
    }
}

/// Immutable prepared state for one `(load, target)` group shared across all workers.
#[derive(Debug)]
pub(crate) struct PreparedGroup {
    /// Bound programs and merged prepared operator graph for this group.
    pub bound: BoundPrograms,
    /// Shared immutable screens prepared for this group.
    pub screens: Screens,
    /// Frozen owner dictionary seeded with load words, unknown reasons, kinds, and screens.
    pub dictionary: FrozenDictionary,
    /// Reserved absent word ID from `Programs::absent_word`.
    pub absent: AbsentWord,
    /// Reserved unknown-reason word IDs in canonical order for this language.
    pub reserved_ids: Box<[TextId]>,
    /// Static kind words indexed by language `KindBits`.
    pub kind_words: WordSlice,
    /// Static fixed field words indexed by `FieldCode` (empty if per-file).
    pub fixed_field_words: WordSlice,
    /// Per-kind text carriage flags indexed by `KindBits`.
    pub text_kinds: Box<[TextCarriage]>,
    /// Mapping from canonical call [`BindingPlace`] to per-group [`BindingNumber`].
    pub place_to_binding: FxHashMap<BindingPlace, BindingNumber>,
    /// Pre-rendered binding refusals for refused places in this group.
    pub refusals: FxHashMap<BindingPlace, BindingRefusal>,
    /// Canonical bindings in this group whose effective cut is `RuleCut::Split`.
    pub cut_places: FxHashSet<BindingPlace>,
    /// Deduplicated crossing output registry for unrestricted crossings in this group.
    pub crossings: CrossingRegistry,
    /// Number of requirement bindings prepared in this group.
    pub requirement_bindings: Count,
    /// Number of requirement programs inserted in this group.
    pub requirement_programs: Count,
}

/// Private backing state of [`FrozenScan`].
pub(crate) struct FrozenScanState<'p, H> {
    /// Canonical call bindings indexed by [`BindingPlace`].
    pub bindings: &'p [ScanBinding],
    /// Linked languages indexed by [`LanguageNumber`].
    pub languages: &'p [ScanLanguage<'p>],
    /// Run-wide repository paths.
    pub paths: &'p [SourcePath<'p>],
    /// Request host table suppliers.
    pub hosted: &'p [H],
    /// Captured static catalog metadata.
    pub catalog: CatalogSnapshot,
    /// Prepared immutable groups keyed by `(load, target)`.
    pub groups: BTreeMap<GroupKey, PreparedGroup>,
    /// Canonical bindings known to have a cross-file `RuleCut::Split` in any prepared group.
    pub cut_bindings: FxHashSet<BindingPlace>,
    /// Total preparation counters charged once across workers.
    pub open_counters: OpenCounters,
}

/// Shared immutable call preparation produced by `ScanWorkers::share` and borrowed by every worker.
pub struct FrozenScan<'p, H>(FrozenScanState<'p, H>);

impl<'p, H> FrozenScan<'p, H> {
    /// Wraps prepared shared state.
    pub(crate) fn from_state(state: FrozenScanState<'p, H>) -> Self {
        Self(state)
    }

    /// Borrows the internal prepared state.
    pub(crate) fn state(&self) -> &FrozenScanState<'p, H> {
        &self.0
    }
}

impl<H> fmt::Debug for FrozenScan<'_, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(FrozenScan))
            .field(stringify!(groups), &self.0.groups.len())
            .field(stringify!(open_counters), &self.0.open_counters)
            .finish()
    }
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
pub(crate) struct FileDemand {
    /// Whether at least one enabled binding can run on this file.
    pub has_plan: Presence,
    /// Whether any runnable binding is cut across files.
    pub has_cut: Presence,
    /// Distinct catalog relations demanded by runnable bindings.
    pub relations: Vec<Relation>,
    /// Distinct named schemas demanded by runnable bindings, in name order.
    pub named: Vec<&'static FileRelation>,
    /// Whether any runnable binding or screen needs projected token words.
    pub needs_words: Presence,
    /// Whether any runnable binding or screen needs grammar fields.
    pub needs_fields: Presence,
    /// Whether any runnable binding uses syntax rendering or named relations.
    pub needs_native: Presence,
    /// Initial binding refusals for enabled bindings in enabled-rule order.
    pub initial_refusals: Vec<InitialRefusal>,
}

impl Default for FileDemand {
    fn default() -> Self {
        Self {
            has_plan: Presence::Absent,
            has_cut: Presence::Absent,
            relations: Vec::new(),
            named: Vec::new(),
            needs_words: Presence::Absent,
            needs_fields: Presence::Absent,
            needs_native: Presence::Absent,
            initial_refusals: Vec::new(),
        }
    }
}

/// Per-group mutable worker state retained across files on one worker thread.
pub(crate) struct GroupWorkerState<S>
where
    S: Tables,
{
    /// Worker evaluator buffers bound to this group's merged `PreparedProgram`.
    pub buffers: FileBuffers<S>,
    /// Mutable run dictionary seeded from `PreparedGroup::dictionary`.
    pub dictionary: Dictionary,
    /// Reusable per-file fact cache sized to catalog length.
    pub fact_cache: FileFactCache<S>,
    /// Cached file-word to run-word translations for catalog fills.
    pub file_word_cache: WordTranslationCache,
    /// Cached named-word to run-word translations for named fills.
    pub named_word_cache: WordTranslationCache,
    /// Reserved symbol-to-run translations for this group.
    pub reserved: ReservedWords,
    /// Shared answer words for all rows published by this worker.
    pub answer_words: AnswerWords,
    /// Per-worker screening scratch (keeps the 4096-slot tagged text memo across files).
    pub screen_scratch: ScreenScratch,
}

/// Core per-worker state independent of the concrete language worker type `W`.
pub(crate) struct ScanScratchCore<'s, S, L, H>
where
    S: Tables,
    L: Locate,
{
    /// Shared immutable call preparation.
    pub shared: &'s FrozenScan<'s, H>,
    /// Cloned per-worker line locator.
    pub locator: L,
    /// Lightweight store handle used for read-only `ScreenFile::facts` lending.
    pub reader_store: S,
    /// Dedicated buffers holding job-referenced host tables populated at `open`.
    pub host_buffers: FileBuffers<S>,
    /// Filled host tables keyed by [`HostSource`], retaining per-source refusals.
    pub host_tables: BTreeMap<HostSource, Result<S::Table, FileRefusal>>,
    /// Per-source hosted lookup adapted by [`HostedNumber`] for the active binding.
    pub host_by_number: FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
    /// Per-group mutable worker states.
    pub groups: BTreeMap<GroupKey, GroupWorkerState<S>>,
    /// Reusable empty syntax tree for unclaimed files or failed reads.
    pub empty_tree: FileTree,
    /// Reusable syntax tree overwritten by each claimed file walk.
    pub visit_tree: FileTree,
    /// Reusable per-file symbol arena cleared at every file boundary.
    pub visit_symbols: Symbols,
    /// Reusable per-file field word buffer for non-fixed vocabularies.
    pub file_field_words: WordSlice,
    /// Reusable per-position token words buffer projected into run dictionary IDs.
    pub position_words: Vec<TextId>,
    /// Cached demands for [`Selection::Common`] selections.
    pub common_demands: FxHashMap<SelectionKey, FileDemand>,
    /// Last screening pass distinct pairs count (copied once per file into `ScanCounters`).
    pub last_distinct_pairs: Count,
    /// Last screening pass literal positions count (copied once per file into `ScanCounters`).
    pub last_literal_positions: Count,
    /// Setup counters returned by `open_counters()`.
    pub open_counters: OpenCounters,
}

/// Opaque per-worker state created by `ScanWorkers::open` and released by `close`.
pub struct ScanScratch<'s, S, L, H, W = ()>
where
    S: Tables,
    L: Locate,
{
    /// Core worker state borrowed during visits and screening passes (`None` only while lent out).
    core: Option<ScanScratchCore<'s, S, L, H>>,
    /// Setup counters observed once after `open`.
    open_counters: OpenCounters,
    /// Opened per-language typed workers indexed by [`LanguageNumber`].
    workers: Vec<Option<W>>,
}

impl<S, L, H, W> fmt::Debug for ScanScratch<'_, S, L, H, W>
where
    S: Tables,
    L: Locate,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ScanScratch))
            .field(stringify!(open_counters), &self.open_counters)
            .field(stringify!(workers), &self.workers.len())
            .finish()
    }
}

impl<'s, S, L, H, W> ScanScratch<'s, S, L, H, W>
where
    S: Tables,
    L: Locate,
{
    /// Constructs a new worker scratch from core state and opened language workers.
    pub(crate) fn from_parts(
        core: Option<ScanScratchCore<'s, S, L, H>>,
        open_counters: OpenCounters,
        workers: Vec<Option<W>>,
    ) -> Self {
        Self {
            core,
            open_counters,
            workers,
        }
    }

    /// Mutably borrows the core worker state if present.
    pub(crate) fn core_mut(&mut self) -> Option<&mut ScanScratchCore<'s, S, L, H>> {
        self.core.as_mut()
    }

    /// Temporarily takes ownership of the core worker state.
    pub(crate) fn take_core(&mut self) -> Option<ScanScratchCore<'s, S, L, H>> {
        self.core.take()
    }

    /// Restores the core worker state after a visit or pass completes.
    pub(crate) fn restore_core(&mut self, core: Option<ScanScratchCore<'s, S, L, H>>) {
        self.core = core;
    }

    /// Mutably borrows the opened per-language workers.
    pub(crate) fn workers_mut(&mut self) -> &mut [Option<W>] {
        &mut self.workers
    }

    /// Returns the worker's setup counters observed after `open`.
    #[must_use = "Record open_counters once per worker after open."]
    pub(crate) fn counters_snapshot(&self) -> OpenCounters {
        self.open_counters
    }

    /// Ends the worker on its opening thread, releasing every held table back to the pool.
    pub(crate) fn release_scratch(mut self) {
        if let Some(mut core) = self.core.take() {
            for group in core.groups.values_mut() {
                group.fact_cache.release_all(&mut group.buffers);
                ryo_operators::run::service::ended(&mut group.buffers);
                ryo_operators::run::service::request_ended(&mut group.buffers);
            }
            for (_, entry) in core.host_tables {
                if let Ok(table) = entry {
                    ryo_operators::run::service::release(&mut core.host_buffers, table);
                }
            }
        }
        self.workers.clear();
    }
}
