//! Opaque `FrozenScan`, `ScanScratch`, and internal per-group worker state types.

use crate::scan::concepts::answers::types::{AbsentWord, AnswerWords};
use crate::scan::concepts::crossing_origins::service::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, LanguageWalkSnapshot, WordTranslationCache,
};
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
use ryo_relations::Relation;
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{Count, ReservedWords, Tables};
use ryo_tree::{FileTree, Presence};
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

/// Worker-owned mutable line/column locator wrapper.
#[derive(Debug)]
pub(crate) struct WorkerLocator<L> {
    /// Concrete per-worker line/column locator.
    pub locator: L,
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
    /// Static per-language walk metadata (expansion inclusion and absent coverage).
    pub walk: LanguageWalkSnapshot,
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

impl<'p, H> From<FrozenScanState<'p, H>> for FrozenScan<'p, H> {
    fn from(state: FrozenScanState<'p, H>) -> Self {
        Self(state)
    }
}

impl<'p, H> AsRef<FrozenScanState<'p, H>> for FrozenScan<'p, H> {
    fn as_ref(&self) -> &FrozenScanState<'p, H> {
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
{
    /// Shared immutable call preparation.
    pub shared: &'s FrozenScan<'s, H>,
    /// Cloned per-worker line locator.
    pub locator: WorkerLocator<L>,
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

/// Private backing state of [`ScanScratch`].
pub(crate) struct ScanScratchState<'s, S, L, H, W = (), I = ()>
where
    S: Tables,
{
    /// Core worker state borrowed during visits and screening passes (`None` only while lent out).
    pub core: Option<ScanScratchCore<'s, S, L, H>>,
    /// Setup counters observed once after `open`.
    pub open_counters: OpenCounters,
    /// Opened per-language typed workers indexed by [`LanguageNumber`].
    pub workers: Vec<Option<W>>,
    /// Measuring adapter retained to record `execute.close` on `WorkerState::close`.
    pub instruments: I,
}

/// Opaque per-worker state created by `ScanWorkers::open` and released by `close`.
pub struct ScanScratch<'s, S, L, H, W = (), I = ()>(ScanScratchState<'s, S, L, H, W, I>)
where
    S: Tables;

impl<'s, S, L, H, W, I> From<ScanScratchState<'s, S, L, H, W, I>> for ScanScratch<'s, S, L, H, W, I>
where
    S: Tables,
{
    fn from(state: ScanScratchState<'s, S, L, H, W, I>) -> Self {
        Self(state)
    }
}

impl<'s, S, L, H, W, I> From<ScanScratch<'s, S, L, H, W, I>> for ScanScratchState<'s, S, L, H, W, I>
where
    S: Tables,
{
    fn from(scratch: ScanScratch<'s, S, L, H, W, I>) -> Self {
        scratch.0
    }
}

impl<'s, S, L, H, W, I> AsRef<ScanScratchState<'s, S, L, H, W, I>>
    for ScanScratch<'s, S, L, H, W, I>
where
    S: Tables,
{
    fn as_ref(&self) -> &ScanScratchState<'s, S, L, H, W, I> {
        &self.0
    }
}

impl<'s, S, L, H, W, I> AsMut<ScanScratchState<'s, S, L, H, W, I>>
    for ScanScratch<'s, S, L, H, W, I>
where
    S: Tables,
{
    fn as_mut(&mut self) -> &mut ScanScratchState<'s, S, L, H, W, I> {
        &mut self.0
    }
}

impl<S, L, H, W, I> fmt::Debug for ScanScratch<'_, S, L, H, W, I>
where
    S: Tables,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(ScanScratch))
            .field(stringify!(open_counters), &self.0.open_counters)
            .field(stringify!(workers), &self.0.workers.len())
            .finish()
    }
}
