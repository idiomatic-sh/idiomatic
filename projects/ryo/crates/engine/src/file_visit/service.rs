// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive owner preparation and worker opening service combining FileVisitService::share, FileVisitService::open_core, ScanScratch lifecycle, and WorkerLocator helpers.

//! Owner call preparation (`FileVisitService::share`), worker opening
//! (`FileVisitService::open_core`), worker scratch lifecycle, and locator helpers.
use super::interface::{
    FilePreparationServicePort, FileVisitServicePort, LanguageGroupsServicePort,
};
use super::types::{
    FileDemand, FilePreparation, FrozenScan, GroupKey, GroupPreparation, GroupSharedHosts,
    GroupWorkerState, LazyGroupOpener, PreparedGroup, ReleaseOffset, ReleaseSchedule, ReleaseTurn,
    ScanScratch, ScanScratchCore, SharedHostTable, SharedHostTables, SharedScan,
    VocabularyResources, WorkerLocator,
};
use crate::answers::types::{AbsentWord, AnswerWordsIndex};
use crate::host_tables::interface::HostTablesServicePort;
use crate::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as Catalog;
use crate::scan::concepts::catalog_snapshot::types::CapturedShape;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use crate::scan::concepts::file_relations::interface::SharedHostServicePort as _;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, PackedHostTable, WordTranslationCache,
};
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::BindingPlace;
use crate::scan::types::LanguageWalkSnapshot;
use crate::scan::types::OpenCounters;
use crate::scan::types::ScanVocabulary;
use crate::scan::types::{
    FileLanguage, HostSource, JobRules, ScanBinding, ScanInputs, ScanLanguage, ScanPoint,
};
use crate::screen::interface::{ScreenPreparationServicePort as _, ScreenServicePort as Screen};
use crate::screen::types::{ScreenPlan, ScreenScratch, ScreenTarget, Screens};
use core::cmp::Reverse;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::{Coverage, FillDemand};
use ryo_operators::compare::types::{Comparator, Function, PlanConstant, PlanExpression};
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::{
    BoundSource, PreparedNode, PreparedOverview, PreparedProgram, RelationInputs, RowFailure,
    RuleOrdinal, StepScope,
};
use ryo_operators::prepare::types::{SelectCall, TreeForm};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::ColoringFingerprint;
use ryo_operators::run::types::FrameColoring;
use ryo_operators::run::types::FrameSlot;
use ryo_operators::run::types::SlotColoring;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::lower::types::{BindingNumber, WorkerRule};
use ryo_plan::partition::types::{CrossingBound, NodeDemand, RuleCut};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::{
    BindLanguage, BindRequest, BoundCutView, BoundEmitView, BoundInputView, BoundNodeView,
    BoundPlanView, BoundPrograms, BoundReadsView, InputSource,
};
use ryo_programs::load::errors::RuleRefusal;
use ryo_programs::load::types::{ProgramAbsentWordView, ProgramSymbolsView};
use ryo_relations::description::types::LanguageName;

use super::types::FileDemandCache;
use super::types::HostRefusals;
use super::types::PreparedGroups;
use crate::screen::types::PositionWordBuffer;
use ryo_relations::catalog::types::{Expansions, NameRef, RelationLookup};
use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_relations::terms::types::{Symbol, UnknownReason};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{CellWord, ColumnName, Count, NameText, ReservedWords};
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::{FileColumns, KindBits, Presence, TokenDemand};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::Arc;

impl<P> Default for SharedHostTables<P> {
    fn default() -> Self {
        Self {
            groups: BTreeMap::new(),
            ungrouped_refusals: BTreeMap::new(),
        }
    }
}

impl Default for FileDemand {
    fn default() -> Self {
        Self {
            has_plan: Presence::Absent,
            has_cut: Presence::Absent,
            named: Vec::new(),
            absent_named: Vec::new(),
            needs_words: Presence::Absent,
            needs_tokens: Presence::Absent,
            fills: FillDemand::Unwanted,
            needs_fields: Presence::Absent,
            needs_native: Presence::Absent,
            initial_refusals: Vec::new(),
        }
    }
}

impl<P> Debug for SharedScan<'_, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(SharedScan))
            .field(stringify!(frozen), &self.frozen)
            .field(stringify!(host_tables), &self.host_tables.groups.len())
            .finish()
    }
}

impl Debug for FrozenScan<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FrozenScan))
            .field(stringify!(vocabularies), &self.vocabularies.len())
            .field(stringify!(groups), &self.groups.0.len())
            .field(stringify!(open_counters), &self.open_counters)
            .finish()
    }
}

impl<S: Tables, Exec: RunServicePort<S>> Debug for GroupWorkerState<S, Exec> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(GroupWorkerState))
            .field(stringify!(partials), &Count::from(&self.fact_cache))
            .finish_non_exhaustive()
    }
}

impl<S: Tables, L, Exec: RunServicePort<S>> Debug for ScanScratchCore<'_, S, L, Exec> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanScratchCore))
            .field(stringify!(groups), &self.groups.len())
            .field(stringify!(host_refusals), &self.host_refusals.0.len())
            .finish_non_exhaustive()
    }
}

impl<S, L, W, I, Exec: RunServicePort<S>> Debug for ScanScratch<'_, S, L, W, I, Exec>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanScratch))
            .field(stringify!(open_counters), &self.open_counters)
            .field(stringify!(workers), &self.workers.len())
            .finish()
    }
}

impl<'s, S, L, W, I, Exec: RunServicePort<S>> ScanScratch<'s, S, L, W, I, Exec>
where
    S: Tables,
{
    /// Constructs a new worker scratch from core state, counters, opened workers, and instruments.
    pub(crate) fn from_parts(
        core: Option<ScanScratchCore<'s, S, L, Exec>>,
        open_counters: OpenCounters,
        workers: Vec<Option<W>>,
        instruments: I,
    ) -> Self {
        Self {
            core,
            common_demands: FileDemandCache::default(),
            open_counters,
            workers,
            instruments,
        }
    }
}

/// Marks any binding place that was never admitted in any target group (refused everywhere or
/// ungrouped) as a cut binding so refused split bindings emit `CutFrontier::Refused` rather than
/// looking implicitly empty during cross-file evaluation.
fn mark_unadmitted_cut_bindings(
    binding_count: Count,
    groups: &BTreeMap<GroupKey, PreparedGroup>,
    cut_bindings: &mut FxHashSet<BindingPlace>,
) {
    for idx in 0_usize..usize::from(binding_count) {
        let place = BindingPlace(Count::from(idx));
        let admitted_anywhere = groups.values().any(|group| {
            group.place_to_binding.contains_key(&place) && !group.refusals.contains_key(&place)
        });
        if !admitted_anywhere {
            let _inserted = cut_bindings.insert(place);
        }
    }
}

/// Language vocabulary and walk snapshot prepared for one target group during owner `share`.
struct TargetLanguageVocab<'p> {
    /// Binding language target.
    bind_lang: BindLanguage<'p>,
    /// Screen language target.
    screen_target: ScreenTarget<'p>,
    /// Reserved unknown-reason dictionary IDs in canonical order.
    reserved_ids: Vec<TextId>,
    /// Interned static kind words indexed by `KindBits`.
    kind_words: WordSlice,
    /// Interned fixed field words indexed by `FieldCode`.
    fixed_field_words: WordSlice,
    /// Per-kind text carriage flags.
    text_kinds: Vec<TextCarriage>,
    /// Static per-language walk metadata.
    walk: LanguageWalkSnapshot,
}

/// Collected binding inputs, dense binding ordinals, and referenced host sources for one group.
struct GroupBindingInputs {
    /// Worker rules passed to `BindServicePort::bind`.
    worker_rules: Vec<WorkerRule>,
    /// Mapping from canonical [`BindingPlace`] to dense group [`BindingNumber`].
    place_to_binding: FxHashMap<BindingPlace, BindingNumber>,
    /// Unique admitted rule ordinals in first-occurrence order.
    admitted_rules: Vec<RuleOrdinal>,
    /// Host sources referenced by bindings in this group.
    host_sources: Vec<HostSource>,
}

/// Collects dense bindings, admitted rule ordinals, and referenced host sources for one group.
fn collect_group_bindings(places: &[BindingPlace], bindings: &[ScanBinding]) -> GroupBindingInputs {
    let mut worker_rules = Vec::with_capacity(places.len());
    let mut place_to_binding = FxHashMap::default();
    let mut admitted_rules = Vec::new();
    let mut seen_rules = BTreeSet::new();
    let mut host_sources = Vec::new();
    for (dense_idx, &place) in places.iter().enumerate() {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let _old = place_to_binding.insert(place, binding_num);
        if let Some(binding) = bindings.get(usize::from(place.0)) {
            if seen_rules.insert(binding.rule) {
                admitted_rules.push(binding.rule);
            }
            if !binding.hosted.is_empty() {
                host_sources.extend(binding.hosted.iter().copied());
            }
            worker_rules.push(WorkerRule {
                rule: binding.rule,
                given: binding.given.to_vec(),
                binding: binding_num,
                slice: binding.slice,
            });
        }
    }
    GroupBindingInputs {
        worker_rules,
        place_to_binding,
        admitted_rules,
        host_sources,
    }
}

/// Once-materialized host tables and shared frozen host dictionary for a single `Programs` load,
/// shared across every language group of that load via `Arc`.
struct LoadSharedHosts<P> {
    /// Frozen dictionary seeded with `load.programs`'s symbols plus all host table words for this load.
    dictionary: FrozenDictionary,
    /// Shared immutable packed host tables interned into `dictionary`.
    tables: Arc<GroupSharedHosts<P>>,
}

/// Bound programs, target vocabulary, and open dictionary ready for screen preparation and freezing.
struct BoundGroupStage<'p, P> {
    /// Bound programs for this group.
    bound: BoundPrograms,
    /// Mutable run dictionary seeded with load symbols, host symbols, kinds, and fields.
    dict: Dictionary,
    /// Reserved absent word ID from `Programs::absent_word`.
    absent: AbsentWord,
    /// Prepared language vocabulary and walk metadata.
    vocab: TargetLanguageVocab<'p>,
    /// Collected binding inputs, dense ordinals, and admitted rule ordinals.
    collected: GroupBindingInputs,
    /// Optional once-materialized shared host tables interned into `dict`'s shared prefix.
    hosts: Option<Arc<GroupSharedHosts<P>>>,
}

/// Completed group state and optional shared hosts after screen preparation and freezing.
struct PreparedGroupWithHosts<P> {
    /// Immutable prepared group metadata, frozen dictionary, and shared reserved words.
    group: PreparedGroup,
    /// Optional once-materialized shared host tables interned into `group.dictionary`'s shared prefix.
    hosts: Option<Arc<GroupSharedHosts<P>>>,
}

/// Constructed sub-service owning call-preparation and worker-opening collaborators.
pub(super) struct FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
{
    /// Table store factory creating per-worker stores.
    stores: St,
    /// Program binder run per compatible load and target during `share`.
    bind: B,
    /// Shared screen preparer run per compatible load and target during `share`.
    prepare_screens: Sc,
    /// Template locator cloned once per worker during `open`.
    locate: L,
    /// Static relation catalog metadata captured once during `share`.
    catalog: Cat,
    /// Per-group upfront relation index builder.
    upfront: Indexing,
    /// Split-binding crossing registration.
    registrar: Register,
    /// Static declared and unknown symbol terms.
    terms: T,
    /// Dictionary factory.
    dictionaries: D,
    /// Resolve shared and job-local host text.
    hosts: Hosts,
    /// Table vocabulary selected by the edge.
    table: Tab,
    /// Build a measured operator worker for each store.
    open_worker: Open,
    /// Measuring adapter.
    instruments: I,
}

impl<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register> Debug
    for FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileVisitService))
            .finish_non_exhaustive()
    }
}

impl<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
    FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
where
    St: StoreFactory,
    B: BindServicePort,
    Sc: Screen,
    L: Locate + Clone,
    Cat: Catalog,
    T: Terms,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Hosts: FileRelationsServicePort + Send + Sync,
    Indexing: UpfrontFillServicePort + Send + Sync,
    Register: CrossingOriginsServicePort + Send + Sync,
    I: Instruments,
{
    /// Constructs a [`FileVisitService`] owning its call-preparation and worker-open collaborators.
    #[must_use = "Store FileVisitService inside ScanService."]
    pub(super) fn new(
        FilePreparation {
            stores,
            bind,
            prepare_screens,
        }: FilePreparation<St, B, Sc>,
        locate: L,
        GroupPreparation {
            catalog,
            upfront,
            registrar,
        }: GroupPreparation<Cat, Indexing, Register>,
        VocabularyResources {
            terms,
            dictionaries,
            table,
        }: VocabularyResources<T, D, Tab>,
        hosts: Hosts,
        open_worker: Open,
        instruments: I,
    ) -> Self {
        Self {
            stores,
            bind,
            prepare_screens,
            locate,
            catalog,
            upfront,
            registrar,
            terms,
            dictionaries,
            hosts,
            table,
            open_worker,
            instruments,
        }
    }
}

/// Per-load deduplicated host sources and eager demand-time host refusals for one worker job.
struct JobHostMetadata {
    /// Deduplicated host sources referenced by the job, grouped by load ordinal.
    host_sources_by_load: BTreeMap<Count, Box<[HostSource]>>,
    /// Host fill refusals surfaced immediately for demand checks before any group opens.
    host_refusals: HostRefusals,
}

/// Collects deduplicated job-referenced host sources per load and eager demand-time host refusals
/// from once-materialized [`SharedHostTables`] without opening any per-language worker groups yet.
fn collect_job_host_metadata<P>(
    shared: &FrozenScan<'_>,
    shared_hosts: &SharedHostTables<P>,
    rules: JobRules<'_>,
) -> JobHostMetadata {
    let mut by_load_vec: BTreeMap<Count, Vec<HostSource>> = BTreeMap::new();
    let mut all_host_sources: Vec<HostSource> = Vec::new();
    for &place in rules.0 {
        let idx = usize::from(place.0);
        if let Some(binding) = shared.bindings.get(idx)
            && !binding.hosted.is_empty()
        {
            by_load_vec
                .entry(binding.load)
                .or_default()
                .extend(binding.hosted.iter().copied());
            all_host_sources.extend(binding.hosted.iter().copied());
        }
    }
    let mut host_sources_by_load: BTreeMap<Count, Box<[HostSource]>> = BTreeMap::new();
    for (load, mut sources) in by_load_vec {
        let mut seen = FxHashSet::default();
        sources.retain(|src| seen.insert(*src));
        let _prev = host_sources_by_load.insert(load, sources.into_boxed_slice());
    }
    let mut host_refusals = BTreeMap::new();
    let mut seen_grouped: FxHashSet<HostSource> = FxHashSet::default();
    for (key, shared_group) in &shared_hosts.groups {
        let Some(group_sources) = host_sources_by_load.get(&key.load) else {
            continue;
        };
        for &src in group_sources {
            if let Some(entry) = shared_group.0.get(&src) {
                let _seen = seen_grouped.insert(src);
                if let Err(err) = entry {
                    let _entry = host_refusals.entry(src).or_insert_with(|| err.clone());
                }
            }
        }
    }
    for src in all_host_sources {
        if !seen_grouped.contains(&src)
            && let Some(err) = shared_hosts.ungrouped_refusals.get(&src)
        {
            let _entry = host_refusals.entry(src).or_insert_with(|| err.clone());
        }
    }
    JobHostMetadata {
        host_sources_by_load,
        host_refusals: HostRefusals(host_refusals),
    }
}

/// Recursively collects step ordinals referenced by a [`NodeDemand`] tree.
fn collect_demand_nodes<'a>(
    bound: &'a BoundPrograms,
    binding: BindingNumber,
    demand: &NodeDemand,
    out: &mut Vec<PlanNodeId>,
) -> Result<(), &'a RuleRefusal> {
    match demand {
        NodeDemand::Column { step, .. } => {
            out.push(BoundNodeView::from((bound, binding, *step)).0?);
        }
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => collect_demand_nodes(bound, binding, inner, out)?,
        NodeDemand::Union(parts) => {
            for part in parts {
                collect_demand_nodes(bound, binding, part, out)?;
            }
        }
    }
    Ok(())
}

/// Resolve all roots before marking a live range. A missing step invalidates
/// this binding, including any already resolved siblings in the same cut.
fn binding_roots<'a>(
    bound: &'a BoundPrograms,
    binding: BindingNumber,
    stack: &mut Vec<PlanNodeId>,
) -> Result<(), &'a RuleRefusal> {
    match BoundCutView::from((bound, binding)).0? {
        RuleCut::FileLocal => stack.push(BoundEmitView::from((bound, binding)).0?.node),
        RuleCut::Split(cut) => {
            for crossing in &cut.crossing {
                stack.push(BoundNodeView::from((bound, binding, crossing.step)).0?);
                match &crossing.bound {
                    CrossingBound::All => {}
                    CrossingBound::BelowAncestorDomain(step) => {
                        stack.push(BoundNodeView::from((bound, binding, *step)).0?);
                    }
                    CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => {
                        collect_demand_nodes(bound, binding, nodes, stack)?;
                    }
                }
            }
        }
        RuleCut::ProjectOnly => {}
    }
    Ok(())
}

/// A literal is node-only when every vocabulary entry with that spelling is in the AST prefix.
fn node_literal(vocab: &TargetLanguageVocab<'_>, value: &PlanExpression) -> Presence {
    let (ScreenTarget::Claimed(target), PlanExpression::Literal(PlanConstant::Text(text))) =
        (vocab.screen_target, value)
    else {
        return Presence::Absent;
    };
    let literal: &str = text.as_ref();
    let prefix = usize::from(vocab.walk.node_kinds);
    let matches = |name: &NameText<'_>| <&str>::from(*name) == literal;
    // Some grammars emit decoded property leaves under a Node vocabulary code.
    let mut entries = target
        .kinds
        .iter()
        .enumerate()
        .filter(|(_, name)| matches(name))
        .peekable();
    if entries.peek().is_some()
        && entries.all(|(code, _)| {
            code < prefix && vocab.text_kinds.get(code) == Some(&TextCarriage::Omitted)
        })
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Prove a single-source predicate excludes every token, including omitted-text tokens.
fn node_condition(
    vocab: &TargetLanguageVocab<'_>,
    expr: &PlanExpression,
    kind_column: &ColumnName,
) -> Presence {
    let kind = |operand: &PlanExpression| matches!(operand, PlanExpression::Column(col) if &col.column == kind_column);
    let proven = match expr {
        PlanExpression::Compare(test) if test.comparator == Comparator::Equal => {
            kind(&test.left) && node_literal(vocab, &test.right) == Presence::Present
                || kind(&test.right) && node_literal(vocab, &test.left) == Presence::Present
        }
        PlanExpression::And(pair) => {
            node_condition(vocab, &pair.left, kind_column) == Presence::Present
                || node_condition(vocab, &pair.right, kind_column) == Presence::Present
        }
        PlanExpression::Or(pair) => {
            node_condition(vocab, &pair.left, kind_column) == Presence::Present
                && node_condition(vocab, &pair.right, kind_column) == Presence::Present
        }
        PlanExpression::In(pair) if kind(&pair.left) => {
            matches!(&*pair.right, PlanExpression::List(items) if items.iter().all(|value| node_literal(vocab,value) == Presence::Present))
        }
        PlanExpression::Call(call) if call.function == Function::GlobAny => {
            matches!(call.arguments.as_slice(), [column, pattern] if kind(column) && node_literal(vocab,pattern) == Presence::Present
                && matches!(pattern, PlanExpression::Literal(PlanConstant::Text(text)) if !text.as_ref().contains(['*','?','[',']','{','}', '\\'])))
        }
        PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_) => false,
    };
    if proven {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Walk only this binding's file roots. A proof applies to the immediate base on this
/// consumer edge, never to other consumers of a shared plan node.
fn binding_needs_tokens(
    bound: &BoundPrograms,
    binding: BindingNumber,
    vocab: &TargetLanguageVocab<'_>,
    stack: &mut Vec<PlanNodeId>,
    seen: &mut FxHashSet<PlanNodeId>,
) -> Presence {
    stack.clear();
    seen.clear();
    if binding_roots(bound, binding, stack).is_err() {
        return Presence::Present;
    }
    let plan = BoundPlanView::from(bound).0;
    let count = usize::from(PreparedOverview::from(plan).node_count);
    while let Some(id) = stack.pop() {
        if usize::try_from(u32::from(id)).unwrap_or(usize::MAX) >= count {
            return Presence::Present;
        }
        if !seen.insert(id) {
            continue;
        }
        let node = PreparedNode::from((plan, id));
        if let SelectCall::Select(select) = SelectCall::from(node.call)
            && let RowCondition::Tested(expr) = &select.condition
            && node.summary.fails == RowFailure::Never
            && select.sources.len() == 1
            && let [BoundSource::Node(input)] = node.sources
            && node.inputs == [*input]
        {
            let base = PreparedNode::from((plan, *input));
            if OperatorName::from(base.call) == OperatorName::Base
                && let [BoundSource::Tree {
                    relation, form: TreeForm::Elements, columns, ..
                }] = base.sources
                // IDs of expanded roots include earlier segments' token counts.
                && !vocab.walk.expansions_included.contains(relation)
            {
                // Reading physical text can fault before the predicate rejects a token.
                if !columns.is_empty()
                    && !columns.iter().any(|column| u32::from(*column) == 2)
                    && (vocab.walk.node_id_demand == TokenDemand::NodesOnly
                        || !columns.iter().any(|column| u32::from(*column) == 0))
                    && let Some(index) = columns.iter().position(|column| u32::from(*column) == 1)
                    && let Some(kind) = base.shape.as_ref().get(index)
                    && node_condition(vocab, expr.as_ref(), &kind.name) == Presence::Present
                {
                    continue;
                }
            }
        }
        for source in node.sources {
            match source {
                BoundSource::Tree { .. } => return Presence::Present,
                BoundSource::Node(input) => stack.push(*input),
                BoundSource::Other | BoundSource::Catalog { .. } => {}
            }
        }
        stack.extend_from_slice(node.inputs);
    }
    Presence::Absent
}

/// Precomputes the static `[first_turn..=last_turn]` liveness intervals, CSR release schedule,
/// and deterministic linear-scan [`SlotColoring`] for every per-file plan node in `bound`.
fn build_release_schedule(
    bound: &BoundPrograms,
    places: &[BindingPlace],
    refusals: &mut FxHashMap<BindingPlace, BindingRefusal>,
) -> ReleaseSchedule {
    let count = places.len();
    let binding_count = Count::from(count);
    let plan = BoundPlanView::from(bound).0;
    let total_nodes = usize::from(PreparedOverview::from(plan).node_count);
    let scheduled = count > 1 && total_nodes > 0;
    let capacity = if scheduled { total_nodes } else { 0 };
    let mut first_turn: Vec<Option<ReleaseTurn>> = vec![None; capacity];
    let mut last_turn: Vec<Option<ReleaseTurn>> = vec![None; capacity];
    let mut visited_turn: Vec<usize> = vec![usize::MAX; capacity];
    let mut stack = Vec::new();
    // Use the same dense order as collect_group_bindings. The place itself
    // is a job-wide ordinal and may be sparse or belong to a different load.
    for (turn, &place) in places.iter().enumerate() {
        let binding_num = BindingNumber(Count::from(turn));
        if refusals.contains_key(&place) {
            continue;
        }
        stack.clear();
        if let Err(reason) = binding_roots(bound, binding_num, &mut stack) {
            let _previous = refusals.insert(place, BindingRefusal::from(reason.to_string()));
            continue;
        }
        if !scheduled {
            continue;
        }
        while let Some(nid) = stack.pop() {
            let Ok(idx) = usize::try_from(u32::from(nid)) else {
                continue;
            };
            if visited_turn.get(idx).copied() == Some(turn) {
                continue;
            }
            if let Some(mark) = visited_turn.get_mut(idx) {
                *mark = turn;
            } else {
                continue;
            }
            if let Some(slot) = first_turn.get_mut(idx)
                && slot.is_none()
            {
                *slot = Some(ReleaseTurn(turn));
            }
            if let Some(slot) = last_turn.get_mut(idx) {
                *slot = Some(ReleaseTurn(turn));
            }
            for &src in PreparedNode::from((plan, nid)).inputs {
                stack.push(src);
            }
            for src in PreparedNode::from((plan, nid)).sources {
                if let BoundSource::Node(prior) = src {
                    stack.push(*prior);
                }
            }
        }
    }

    if !scheduled {
        return ReleaseSchedule::default();
    }
    let coloring = compute_slot_coloring(plan, &first_turn, &last_turn);
    pack_release_schedule(plan, &last_turn, binding_count, coloring)
}

#[cfg(test)]
pub(super) fn build_release_schedule_for_test(
    bound: &BoundPrograms,
    places: &[BindingPlace],
    refusals: &mut FxHashMap<BindingPlace, BindingRefusal>,
) -> ReleaseSchedule {
    build_release_schedule(bound, places, refusals)
}

/// Deterministic O(N log N) linear-scan register allocator assigning reusable physical
/// [`FrameSlot`]s to per-file plan nodes with disjoint `[first_turn..=last_turn]` intervals.
fn compute_slot_coloring(
    plan: &PreparedProgram,
    first_turn: &[Option<ReleaseTurn>],
    last_turn: &[Option<ReleaseTurn>],
) -> FrameColoring {
    let total_nodes = last_turn.len();
    let mut intervals: Vec<(usize, usize, usize)> = Vec::new();
    for idx in 0..total_nodes {
        if let (Some(Some(first)), Some(Some(last))) = (first_turn.get(idx), last_turn.get(idx))
            && let Ok(raw) = u32::try_from(idx)
            && PreparedNode::from((plan, PlanNodeId::from(raw))).scope == StepScope::PerFile
        {
            intervals.push((first.0, last.0, idx));
        }
    }
    if intervals.is_empty() {
        return FrameColoring::Identity;
    }
    intervals.sort_unstable();

    let mut node_to_slot = vec![FrameSlot(u32::MAX); total_nodes];
    let mut active: BinaryHeap<Reverse<(usize, u32)>> = BinaryHeap::new();
    let mut free_slots: BinaryHeap<Reverse<u32>> = BinaryHeap::new();
    let mut next_slot = 0_u32;

    for (first, last, node_idx) in intervals {
        while let Some(&Reverse((end_turn, freed))) = active.peek() {
            if end_turn < first {
                let _popped = active.pop();
                free_slots.push(Reverse(freed));
            } else {
                break;
            }
        }
        let assigned = if let Some(Reverse(reused)) = free_slots.pop() {
            reused
        } else {
            let fresh = next_slot;
            next_slot = next_slot.saturating_add(1_u32);
            fresh
        };
        if let Some(slot) = node_to_slot.get_mut(node_idx) {
            *slot = FrameSlot(assigned);
        }
        active.push(Reverse((last, assigned)));
    }

    let slot_count = Count::from(usize::try_from(next_slot).unwrap_or(total_nodes));
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ u64::from(next_slot);
    for slot in &node_to_slot {
        hash ^= u64::from(slot.0);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    FrameColoring::Colored(Arc::new(SlotColoring {
        fingerprint: ColoringFingerprint(hash),
        node_to_slot: node_to_slot.into_boxed_slice(),
        slot_count,
    }))
}

/// Packs per-node final consumer turns into a compact CSR [`ReleaseSchedule`].
fn pack_release_schedule(
    plan: &PreparedProgram,
    last_turn: &[Option<ReleaseTurn>],
    binding_count: Count,
    coloring: FrameColoring,
) -> ReleaseSchedule {
    let count = usize::from(binding_count);
    let mut counts = vec![0_usize; count];
    let mut scheduled_total = 0_usize;
    for (idx, &maybe_turn) in last_turn.iter().enumerate() {
        if let Some(ReleaseTurn(turn)) = maybe_turn
            && turn + 1_usize < count
            && let Ok(raw) = u32::try_from(idx)
            && PreparedNode::from((plan, PlanNodeId::from(raw))).scope == StepScope::PerFile
            && let Some(bucket) = counts.get_mut(turn)
        {
            *bucket += 1_usize;
            scheduled_total += 1_usize;
        }
    }
    if scheduled_total == 0_usize {
        return ReleaseSchedule {
            nodes: Box::new([]),
            offsets: Box::new([]),
            coloring,
        };
    }

    let mut offsets = Vec::with_capacity(count + 1_usize);
    let mut acc = 0_usize;
    offsets.push(ReleaseOffset(0_usize));
    for bucket in &counts {
        acc += *bucket;
        offsets.push(ReleaseOffset(acc));
    }
    let mut cursor: Vec<usize> = offsets
        .get(..count)
        .unwrap_or_default()
        .iter()
        .map(|offset| offset.0)
        .collect();
    let mut nodes = vec![PlanNodeId::from(0_u32); scheduled_total];
    for (idx, &maybe_turn) in last_turn.iter().enumerate() {
        if let Some(ReleaseTurn(turn)) = maybe_turn
            && turn + 1_usize < count
            && let Ok(raw) = u32::try_from(idx)
        {
            let nid = PlanNodeId::from(raw);
            if PreparedNode::from((plan, nid)).scope == StepScope::PerFile
                && let Some(pos) = cursor.get_mut(turn)
                && let Some(slot) = nodes.get_mut(*pos)
            {
                *slot = nid;
                *pos += 1_usize;
            }
        }
    }

    ReleaseSchedule {
        nodes: nodes.into_boxed_slice(),
        offsets: offsets.into_boxed_slice(),
        coloring,
    }
}

/// Borrowed call preparation reader binding a [`FileVisitService`] owner, host suppliers,
/// and source-word classifiers.
pub(super) struct PreparationReader<'a, 'p, Owner, H, W> {
    /// Owning file-visit policy service.
    owner: &'a Owner,
    /// Host table suppliers bound for this preparation pass.
    hosted: &'p [H],
    /// Per-language source-word classifiers indexed by `LanguageNumber`.
    source_words: &'p [W],
    /// Fallback classifier used for unclaimed files or languages without an explicit classifier.
    unclaimed_words: &'p W,
}

/// Borrowed worker-core writer binding a [`FileVisitService`] owner to a `ScanScratchCore` for
/// lazy per-language group opening.
pub(super) struct LanguageOpenerWriter<'a, 's, Owner, St, L, Exec>
where
    St: StoreFactory,
    Exec: RunServicePort<St::Store>,
{
    /// Owning file-visit policy service.
    owner: &'a Owner,
    /// Worker scratch core to populate lazily per visited language.
    core: &'a mut ScanScratchCore<'s, St::Store, L, Exec>,
}

impl<'a, 'p, Owner, H, W> PreparationReader<'a, 'p, Owner, H, W> {
    /// Binds owning file-visit service, host suppliers, and source-word classifiers for `share`.
    pub(super) fn with(
        owner: &'a Owner,
        hosted: &'p [H],
        source_words: &'p [W],
        unclaimed_words: &'p W,
    ) -> Self {
        Self {
            owner,
            hosted,
            source_words,
            unclaimed_words,
        }
    }
}

impl<'a, 'p, Owner, H, W> From<(&'a Owner, &'p [H], &'p [W], &'p W)>
    for PreparationReader<'a, 'p, Owner, H, W>
{
    fn from(
        (owner, hosted, source_words, unclaimed_words): (&'a Owner, &'p [H], &'p [W], &'p W),
    ) -> Self {
        Self::with(owner, hosted, source_words, unclaimed_words)
    }
}

impl<'a, 's, Owner, St, L, Exec> LanguageOpenerWriter<'a, 's, Owner, St, L, Exec>
where
    St: StoreFactory,
    Exec: RunServicePort<St::Store>,
{
    /// Binds owning file-visit service and worker scratch core for lazy group opening.
    pub(super) fn with(
        owner: &'a Owner,
        core: &'a mut ScanScratchCore<'s, St::Store, L, Exec>,
    ) -> Self {
        Self { owner, core }
    }
}

impl<'a, 's, Owner, St, L, Exec> From<(&'a Owner, &'a mut ScanScratchCore<'s, St::Store, L, Exec>)>
    for LanguageOpenerWriter<'a, 's, Owner, St, L, Exec>
where
    St: StoreFactory,
    Exec: RunServicePort<St::Store>,
{
    fn from((owner, core): (&'a Owner, &'a mut ScanScratchCore<'s, St::Store, L, Exec>)) -> Self {
        Self::with(owner, core)
    }
}

/// Collects referenced host sources grouped by load ordinal across all declared targets.
fn collect_load_host_sources(inputs: &ScanInputs<'_>) -> BTreeMap<Count, Vec<HostSource>> {
    let mut load_host_sources: BTreeMap<Count, Vec<HostSource>> = BTreeMap::new();
    for target in inputs.targets {
        for &place in target.bindings {
            if let Some(binding) = inputs.bindings.get(usize::from(place.0))
                && !binding.hosted.is_empty()
            {
                load_host_sources
                    .entry(binding.load)
                    .or_default()
                    .extend(binding.hosted.iter().copied());
            }
        }
    }
    load_host_sources
}

/// Collects host sources referenced only by ungrouped bindings missing from `filled_sources`.
fn collect_ungrouped_host_sources(
    inputs: &ScanInputs<'_>,
    filled_sources: &FxHashSet<HostSource>,
) -> Vec<HostSource> {
    let mut ungrouped_sources = Vec::new();
    for binding in inputs.bindings {
        for &src in &binding.hosted {
            if !filled_sources.contains(&src) {
                ungrouped_sources.push(src);
            }
        }
    }
    ungrouped_sources
}

/// Accumulates prepared target groups, cut bindings, and open counters across `(load, language)`.
struct PreparedTargetAccumulator<P> {
    /// Prepared immutable groups keyed by `(load, language)`.
    groups: BTreeMap<GroupKey, PreparedGroup>,
    /// Declared target languages.
    target_languages: FxHashSet<FileLanguage>,
    /// Split cut bindings across prepared groups.
    cut_bindings: FxHashSet<BindingPlace>,
    /// Per-group once-materialized shared host tables.
    host_groups: BTreeMap<GroupKey, Arc<GroupSharedHosts<P>>>,
    /// Aggregate requirement bindings count.
    total_bindings: Count,
    /// Aggregate requirement programs count.
    total_programs: Count,
    /// Aggregate certified roots count.
    total_bound_proofs: Count,
}

/// Inserts a prepared group and optional shared host tables into `accum`.
fn record_prepared_group<P>(
    accum: &mut PreparedTargetAccumulator<P>,
    key: GroupKey,
    prepared: PreparedGroupWithHosts<P>,
) {
    accum.total_bindings = Count::from(
        usize::from(accum.total_bindings) + usize::from(prepared.group.requirement_bindings),
    );
    accum.total_programs = Count::from(
        usize::from(accum.total_programs) + usize::from(prepared.group.requirement_programs),
    );
    accum.total_bound_proofs = Count::from(
        usize::from(accum.total_bound_proofs)
            + usize::from(ScreenPlan::from(&prepared.group.screens).certified_roots),
    );
    accum
        .cut_bindings
        .extend(prepared.group.cut_places.iter().copied());
    let _old = accum.groups.insert(key, prepared.group);
    if let Some(tables) = prepared.hosts {
        let _old_hosts = accum.host_groups.insert(key, tables);
    }
}

impl<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
    FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
where
    St: StoreFactory + Send + Sync,
    B: BindServicePort + Send + Sync,
    Sc: Screen,
    L: Locate + Clone + Send + Sync,
    Cat: Catalog + Send + Sync,
    T: Terms + Send + Sync,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Hosts: FileRelationsServicePort + Send + Sync,
    Indexing: UpfrontFillServicePort + Send + Sync,
    Register: CrossingOriginsServicePort + Send + Sync,
    I: Instruments,
{
    /// Reserves unknown reasons, captures walk coverage/expansions, and interns static kind/field
    /// vocabularies for one target language.
    fn prepare_target_vocab<'p>(
        &self,
        language: FileLanguage,
        languages: &'p [ScanLanguage<'p>],
        dict: &mut Dictionary,
    ) -> TargetLanguageVocab<'p> {
        let lang = match language {
            FileLanguage::Claimed(lang_num) => {
                languages.get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            }
            FileLanguage::Unclaimed => None,
        };
        let Some(lang) = lang else {
            return TargetLanguageVocab {
                bind_lang: BindLanguage::Unclaimed,
                screen_target: ScreenTarget::Unclaimed,
                reserved_ids: Vec::new(),
                kind_words: WordSlice::default(),
                fixed_field_words: WordSlice::default(),
                text_kinds: Vec::new(),
                walk: LanguageWalkSnapshot::default(),
            };
        };
        let vocabulary = lang.vocabulary;
        let mut reserved_ids = Vec::new();
        for reason in vocabulary.unknowns {
            let spelling: &str = reason.text.into();
            let id = self
                .dictionaries
                .reserve(dict, TextBytes::from(spelling.as_bytes()));
            reserved_ids.push(id);
        }
        let kind_ids: Vec<_> = lang
            .screen
            .kinds
            .iter()
            .map(|name| {
                self.dictionaries
                    .intern(dict, TextBytes::from(<&str>::from(*name).as_bytes()))
            })
            .collect();
        let field_ids: Vec<_> = lang
            .screen
            .fields
            .iter()
            .map(|name| {
                self.dictionaries
                    .intern(dict, TextBytes::from(<&str>::from(*name).as_bytes()))
            })
            .collect();
        TargetLanguageVocab {
            bind_lang: BindLanguage::Claimed(lang.linked),
            screen_target: ScreenTarget::Claimed(lang.screen),
            reserved_ids,
            kind_words: WordSlice::from_iter(kind_ids),
            fixed_field_words: WordSlice::from_iter(field_ids),
            text_kinds: vocabulary.text_kinds.clone(),
            walk: vocabulary.walk.clone(),
        }
    }

    /// Seeds the dictionary, binds admitted rules, and populates walk input relations for one
    /// `(load, target)` group prior to screen preparation.
    fn bind_group<'p>(
        &self,
        key: GroupKey,
        places: &[BindingPlace],
        inputs: &ScanInputs<'p>,
        load_hosts: Option<&LoadSharedHosts<<St::Store as PackTables>::Packed>>,
    ) -> Option<BoundGroupStage<'p, <St::Store as PackTables>::Packed>> {
        let load = inputs.loads.get(usize::from(key.load))?;
        let collected = collect_group_bindings(places, inputs.bindings);
        let (seed_dict, shared_hosts) = match load_hosts {
            Some(hosts) if !collected.host_sources.is_empty() => {
                (&hosts.dictionary, Some(Arc::clone(&hosts.tables)))
            }
            _ => (ProgramSymbolsView::from(load.programs).0, None),
        };
        let mut dict = self.dictionaries.seeded(seed_dict);
        let absent = AbsentWord::Known(ProgramAbsentWordView::from(load.programs).0);
        let mut vocab = self.prepare_target_vocab(key.language, inputs.languages, &mut dict);

        let bound = self.bind.bind(
            load.programs,
            BindRequest {
                language: vocab.bind_lang,
                bindings: &collected.worker_rules,
                kind_words: vocab.kind_words.as_ref(),
            },
            &mut dict,
        );
        self.populate_walk_input_relations(
            &bound,
            places,
            &collected.place_to_binding,
            &mut vocab.walk,
        );
        Some(BoundGroupStage {
            bound,
            dict,
            absent,
            vocab,
            collected,
            hosts: shared_hosts,
        })
    }

    /// Finalizes one bound group after screen preparation: registers crossings, builds upfront
    /// index and release schedule, precomputes reserved translations, and freezes the dictionary.
    fn finalize_group(
        &self,
        places: &[BindingPlace],
        catalog: &CatalogSnapshot,
        mut stage: BoundGroupStage<'_, <St::Store as PackTables>::Packed>,
        screens: Screens,
    ) -> PreparedGroupWithHosts<<St::Store as PackTables>::Packed> {
        let mut refusals = FxHashMap::default();
        let mut cut_places = FxHashSet::default();
        let mut crossings = CrossingRegistry::default();
        let mut requirement_bindings = 0_usize;
        let mut stack = Vec::new();
        let mut seen = FxHashSet::default();
        for &place in places {
            if let Some(&binding_num) = stage.collected.place_to_binding.get(&place) {
                match BoundReadsView::from((&stage.bound, binding_num)).0 {
                    Ok(_) => {
                        requirement_bindings += 1_usize;
                        if binding_needs_tokens(
                            &stage.bound,
                            binding_num,
                            &stage.vocab,
                            &mut stack,
                            &mut seen,
                        ) == Presence::Present
                        {
                            let _inserted = stage.vocab.walk.token_bindings.insert(binding_num);
                        }
                        if matches!(
                            BoundCutView::from((&stage.bound, binding_num)).0,
                            Ok(RuleCut::Split(_))
                        ) {
                            let _inserted = cut_places.insert(place);
                            self.registrar
                                .register(&mut crossings, &stage.bound, binding_num);
                        }
                    }
                    Err(rule_refusal) => {
                        let _old =
                            refusals.insert(place, BindingRefusal::from(rule_refusal.to_string()));
                    }
                }
            }
        }
        let upfront_index = UpfrontFillServicePort::build(
            &self.upfront,
            catalog,
            &stage.vocab.walk,
            &stage.bound,
            Count::from(places.len()),
        );
        let release_schedule = build_release_schedule(&stage.bound, places, &mut refusals);
        let requirement_programs = ScreenPlan::from(&screens).requirement_programs;
        let reserved = self.build_reserved_words_from_parts(
            stage.absent,
            &stage.vocab.reserved_ids,
            &mut stage.dict,
        );
        let frozen_dict = self.dictionaries.freeze(stage.dict);
        PreparedGroupWithHosts {
            group: PreparedGroup {
                bound: stage.bound,
                screens,
                dictionary: frozen_dict,
                absent: stage.absent,
                reserved_ids: stage.vocab.reserved_ids.into_boxed_slice(),
                reserved,
                kind_words: stage.vocab.kind_words,
                fixed_field_words: stage.vocab.fixed_field_words,
                text_kinds: stage.vocab.text_kinds.into_boxed_slice(),
                walk: stage.vocab.walk,
                place_to_binding: stage.collected.place_to_binding,
                refusals,
                cut_places,
                crossings,
                upfront_index,
                release_schedule,
                requirement_bindings: Count::from(requirement_bindings),
                requirement_programs,
            },
            hosts: stage.hosts,
        }
    }

    /// Records catalog `Relation` identity per `RelationInput` so tree-supplied `InputSource::Absent`
    /// inputs resolve their exact effective node extent under `expansions_included`.
    fn populate_walk_input_relations(
        &self,
        bound: &BoundPrograms,
        places: &[BindingPlace],
        place_to_binding: &FxHashMap<BindingPlace, BindingNumber>,
        walk: &mut LanguageWalkSnapshot,
    ) {
        let bound_plan = BoundPlanView::from(bound).0;
        let demands = PreparedOverview::from(bound_plan).demands;
        if demands.is_empty() {
            return;
        }
        let mut absent_inputs: FxHashSet<RelationInput> = FxHashSet::default();
        for demand in demands {
            match BoundInputView::from((bound, demand.input)).0 {
                InputSource::Absent => {
                    let _ins = absent_inputs.insert(demand.input);
                }
                InputSource::Filled(_) | InputSource::Named(_) | InputSource::Hosted(_) => {}
                InputSource::Project(name) => {
                    if let RelationLookup::Found(rel) =
                        self.catalog.relation_named(NameRef::from(name.as_ref()))
                    {
                        let _proj = walk.project_supplied.insert(rel);
                    }
                }
            }
        }
        if absent_inputs.is_empty() {
            return;
        }
        let mut pending: Vec<PlanNodeId> = Vec::new();
        let mut visited: FxHashSet<PlanNodeId> = FxHashSet::default();
        for &place in places {
            let Some(&binding_num) = place_to_binding.get(&place) else {
                continue;
            };
            if BoundReadsView::from((bound, binding_num)).0.is_err() {
                continue;
            }
            if let Ok(emit) = BoundEmitView::from((bound, binding_num)).0 {
                pending.push(emit.node);
            }
            while let Some(node_id) = pending.pop() {
                if !visited.insert(node_id) {
                    continue;
                }
                for direct in RelationInputs::from((bound_plan, node_id)) {
                    if absent_inputs.contains(&direct.input) {
                        let _prev = walk.input_relations.insert(direct.input, direct.relation);
                    }
                }
                for source in PreparedNode::from((bound_plan, node_id)).sources {
                    if let BoundSource::Node(prior) = source {
                        pending.push(*prior);
                    }
                }
            }
        }
    }

    /// Builds a shared [`ReservedWords`] map from an absent word sentinel, reserved
    /// unknown-reason IDs, and declared/unknown symbol terms.
    fn build_reserved_words_from_parts(
        &self,
        absent: AbsentWord,
        reserved_ids: &[TextId],
        dict: &mut Dictionary,
    ) -> ReservedWords {
        let absent_cell = match absent {
            AbsentWord::Known(id) => CellWord::from(u64::from(u32::from(id))),
            AbsentWord::Missing => CellWord::from(0_u64),
        };
        let mut reserved = self.table.reserved_words(absent_cell);
        self.table.reserve(
            &mut reserved,
            CellWord::from(u64::from(u32::from(Symbol::NO_SYMBOL))),
            absent_cell,
        );
        for declared in self.terms.declared_terms() {
            let run_id = self.dictionaries.intern(
                dict,
                TextBytes::from(<&str>::from(declared.text).as_bytes()),
            );
            self.table.reserve(
                &mut reserved,
                CellWord::from(u64::from(u32::from(declared.symbol))),
                CellWord::from(u64::from(u32::from(run_id))),
            );
        }
        for (idx, &run_id) in reserved_ids.iter().enumerate() {
            let reason = UnknownReason::from(u8::try_from(idx).unwrap_or(u8::MAX));
            let sym = self.terms.unknown_symbol(reason);
            self.table.reserve(
                &mut reserved,
                CellWord::from(u64::from(u32::from(sym))),
                CellWord::from(u64::from(u32::from(run_id))),
            );
        }
        reserved
    }
}

/// Groups one target's binding places by load ordinal while preserving binding order.
fn group_target_places_by_load(
    bindings: &[ScanBinding],
    target_bindings: &[BindingPlace],
) -> BTreeMap<Count, Vec<BindingPlace>> {
    let mut by_load: BTreeMap<Count, Vec<BindingPlace>> = BTreeMap::new();
    for &place in target_bindings {
        if let Some(binding) = bindings.get(usize::from(place.0)) {
            by_load.entry(binding.load).or_default().push(place);
        }
    }
    by_load
}

/// Selects the per-language source-word classifier or the unclaimed fallback.
fn word_classifier_for_language<'p, W>(
    language: FileLanguage,
    source_words: &'p [W],
    unclaimed_words: &'p W,
) -> &'p W {
    match language {
        FileLanguage::Claimed(lang_num) => source_words
            .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            .unwrap_or(unclaimed_words),
        FileLanguage::Unclaimed => unclaimed_words,
    }
}

/// Records only failed host table population results into the ungrouped refusal map.
fn record_ungrouped_refusals<T>(
    extra: BTreeMap<HostSource, Result<T, FileRefusal>>,
    ungrouped_refusals: &mut BTreeMap<HostSource, FileRefusal>,
) {
    for (src, res) in extra {
        if let Err(err) = res {
            let _entry = ungrouped_refusals.entry(src).or_insert(err);
        }
    }
}

/// Packages finalized group outputs and host refusals into the shared frozen scan snapshot.
fn finish_shared_scan<P>(
    inputs: ScanInputs<'_>,
    snapshot: CatalogSnapshot,
    accum: PreparedTargetAccumulator<P>,
    ungrouped_refusals: BTreeMap<HostSource, FileRefusal>,
) -> SharedScan<'_, P> {
    for group in accum.groups.values() {
        for &rel in &group.upfront_index.relations {
            let _warmed = CapturedShape::from((&snapshot, rel));
        }
        let plan = BoundPlanView::from(&group.bound).0;
        let node_count = usize::from(PreparedOverview::from(plan).node_count);
        for idx in 0_usize..node_count {
            let node_id = PlanNodeId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            for direct in RelationInputs::from((plan, node_id)) {
                let _warmed = CapturedShape::from((&snapshot, direct.relation));
            }
        }
    }
    let vocabularies = inputs
        .languages
        .iter()
        .map(|lang| lang.vocabulary)
        .collect();
    SharedScan {
        frozen: FrozenScan {
            bindings: inputs.bindings,
            vocabularies,
            paths: inputs.paths,
            catalog: snapshot,
            groups: PreparedGroups(accum.groups),
            target_languages: accum.target_languages,
            cut_bindings: accum.cut_bindings,
            open_counters: OpenCounters {
                requirement_bindings: accum.total_bindings,
                requirement_programs: accum.total_programs,
                bound_proofs: accum.total_bound_proofs,
            },
        },
        host_tables: SharedHostTables {
            groups: accum.host_groups,
            ungrouped_refusals,
        },
    }
}

/// Stores packed host tables for `load_ord` and records all seen sources in `filled_sources`.
fn record_load_shared_hosts<P>(
    shared_by_load: &mut BTreeMap<Count, LoadSharedHosts<P>>,
    filled_sources: &mut FxHashSet<HostSource>,
    load_ord: Count,
    packed: BTreeMap<HostSource, Result<PackedHostTable<P>, FileRefusal>>,
    dictionary: FrozenDictionary,
) {
    let mapped = packed
        .into_iter()
        .map(|(src, res)| {
            let _seen = filled_sources.insert(src);
            (
                src,
                res.map(|entry| SharedHostTable {
                    shape: entry.shape,
                    packed: entry.packed,
                }),
            )
        })
        .collect();
    let _prev = shared_by_load.insert(
        load_ord,
        LoadSharedHosts {
            dictionary,
            tables: Arc::new(GroupSharedHosts(mapped)),
        },
    );
}

impl<
    'p,
    H: HostTablesServicePort + 'p,
    W: SourceWordsServicePort + 'p,
    St,
    B,
    Sc,
    L,
    Cat,
    T,
    D,
    Tab,
    I,
    Hosts,
    Open,
    Indexing,
    Register,
> FilePreparationServicePort<'p, St, H, W>
    for PreparationReader<
        '_,
        'p,
        FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>,
        H,
        W,
    >
where
    St: StoreFactory + Send + Sync,
    B: BindServicePort + Send + Sync,
    Sc: Screen,
    L: Locate + Clone + Send + Sync,
    Cat: Catalog + Send + Sync,
    T: Terms + Send + Sync,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Hosts: FileRelationsServicePort + Send + Sync,
    Indexing: UpfrontFillServicePort + Send + Sync,
    Register: CrossingOriginsServicePort + Send + Sync,
    I: Instruments,
{
    fn share_with_hosts(
        self,
        inputs: ScanInputs<'p>,
    ) -> SharedScan<'p, <St::Store as PackTables>::Packed> {
        let owner = self.owner;
        let share_start = owner.instruments.enter(ScanPoint::Share.into());
        let snapshot = owner.catalog.capture();
        let mut share_store: Option<St::Store> = None;
        let mut filled_sources: FxHashSet<HostSource> = FxHashSet::default();
        let mut shared_by_load = BTreeMap::new();
        for (load_ord, sources) in collect_load_host_sources(&inputs) {
            let Some(load) = inputs.loads.get(usize::from(load_ord)) else {
                continue;
            };
            let store =
                share_store.get_or_insert_with(|| owner.stores.worker(WorkerShare(Count::from(1))));
            let mut load_dict = owner
                .dictionaries
                .seeded(ProgramSymbolsView::from(load.programs).0);
            let packed = Hosts::Shared::from((&owner.hosts, &mut *store, self.hosted))
                .fill_shared_host_tables(&sources, &mut load_dict);
            let frozen_host_dict = owner.dictionaries.freeze(load_dict);
            record_load_shared_hosts(
                &mut shared_by_load,
                &mut filled_sources,
                load_ord,
                packed.0,
                frozen_host_dict,
            );
        }
        let mut accum = PreparedTargetAccumulator {
            groups: BTreeMap::new(),
            target_languages: FxHashSet::default(),
            cut_bindings: FxHashSet::default(),
            host_groups: BTreeMap::new(),
            total_bindings: Count::from(0_usize),
            total_programs: Count::from(0_usize),
            total_bound_proofs: Count::from(0_usize),
        };
        for target in inputs.targets {
            let _inserted = accum.target_languages.insert(target.language);
            let by_load = group_target_places_by_load(inputs.bindings, target.bindings);
            for (load, places) in by_load {
                let key = GroupKey {
                    load,
                    language: target.language,
                };
                let bind_start = owner.instruments.enter(ScanPoint::ScanBind.into());
                let prepared = if let Some(load_entry) = inputs.loads.get(usize::from(key.load))
                    && let Some(mut stage) =
                        owner.bind_group(key, &places, &inputs, shared_by_load.get(&load))
                {
                    let word_classifier = word_classifier_for_language(
                        key.language,
                        self.source_words,
                        self.unclaimed_words,
                    );
                    let screens = Sc::Preparation::from((&owner.prepare_screens, word_classifier))
                        .prepare_screens(
                            load_entry.programs,
                            load_entry.requirements,
                            &stage.bound,
                            &stage.collected.admitted_rules,
                            stage.vocab.screen_target,
                            &mut stage.dict,
                        );
                    Some(owner.finalize_group(&places, &snapshot, stage, screens))
                } else {
                    None
                };
                owner.instruments.leave(bind_start, &[]);
                if let Some(group) = prepared {
                    record_prepared_group(&mut accum, key, group);
                }
            }
        }
        mark_unadmitted_cut_bindings(
            Count::from(inputs.bindings.len()),
            &accum.groups,
            &mut accum.cut_bindings,
        );
        drop(shared_by_load);
        let ungrouped_sources = collect_ungrouped_host_sources(&inputs, &filled_sources);
        let mut ungrouped_refusals = BTreeMap::new();
        if !ungrouped_sources.is_empty() {
            let store =
                share_store.get_or_insert_with(|| owner.stores.worker(WorkerShare(Count::from(1))));
            let mut scratch_dict = owner.dictionaries.layer(&FrozenDictionary::default());
            let extra = Hosts::Shared::from((&owner.hosts, &mut *store, self.hosted))
                .fill_shared_host_tables(&ungrouped_sources, &mut scratch_dict);
            record_ungrouped_refusals(extra.0, &mut ungrouped_refusals);
        }

        owner.instruments.leave(share_start, &[]);
        finish_shared_scan(inputs, snapshot, accum, ungrouped_refusals)
    }
}

impl<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register, Exec>
    LanguageGroupsServicePort
    for LanguageOpenerWriter<
        '_,
        '_,
        FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>,
        St,
        L,
        Exec,
    >
where
    St: StoreFactory + Send + Sync,
    B: BindServicePort + Send + Sync,
    Sc: Screen,
    L: Locate + Clone + Send + Sync,
    Cat: Catalog + Send + Sync,
    T: Terms + Send + Sync,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Hosts: FileRelationsServicePort + Send + Sync,
    Indexing: UpfrontFillServicePort + Send + Sync,
    Register: CrossingOriginsServicePort + Send + Sync,
    I: Instruments,
    Open: Fn(St::Store) -> Exec + Send + Sync,
    Exec: RunServicePort<St::Store>,
{
    fn ensure_language_groups_opened(&mut self, language: FileLanguage) {
        let Some(opener) = self.core.lazy_opener.as_mut() else {
            return;
        };
        if !opener.opened_languages.insert(language) {
            return;
        }
        let matching_keys: Vec<GroupKey> = self
            .core
            .shared
            .groups
            .0
            .keys()
            .copied()
            .filter(|key| key.language == language)
            .collect();
        for key in matching_keys {
            let Some(group) = self.core.shared.groups.0.get(&key) else {
                continue;
            };
            let buffers = (self.owner.open_worker)(self.owner.stores.worker(opener.share));
            let dictionary = self.owner.dictionaries.layer(&group.dictionary);
            let reserved = group.reserved.clone();
            if let Some(group_sources) = opener.host_sources_by_load.get(&key.load)
                && !group_sources.is_empty()
                && let Some(shared_group) = opener.shared_hosts.groups.get(&key)
            {
                let mut tables: BTreeMap<HostSource, Result<_, FileRefusal>> = BTreeMap::new();
                for &src in group_sources {
                    let Some(entry) = shared_group.0.get(&src) else {
                        continue;
                    };
                    let res = match entry {
                        Ok(shared_table) => {
                            let prepared =
                                self.core.host_buffers.writes().prepare(&shared_table.shape);
                            self.core
                                .host_buffers
                                .writes()
                                .population(&prepared, &[&shared_table.packed])
                                .map_err(FileRefusal::Table)
                        }
                        Err(err) => Err(err.clone()),
                    };
                    let _old = tables.insert(src, res);
                }
                if !tables.is_empty() {
                    let _old_tables = self.core.group_host_tables.insert(key, tables);
                }
            }
            let _old = self.core.groups.insert(
                key,
                GroupWorkerState {
                    buffers: Box::new(buffers),
                    dictionary,
                    fact_cache: FileFactCache::from(opener.rel_count),
                    file_word_cache: WordTranslationCache::default(),
                    named_word_cache: WordTranslationCache::default(),
                    reserved,
                    answer_words: AnswerWordsIndex::default(),
                    screen_scratch: ScreenScratch::default(),
                    lines_interned: Presence::Absent,
                },
            );
        }
        if self.core.groups.len() == self.core.shared.groups.0.len() {
            self.core.lazy_opener = None;
        }
    }
}

impl<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register, Exec>
    FileVisitServicePort<St>
    for FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>
where
    St: StoreFactory + Send + Sync,
    B: BindServicePort + Send + Sync,
    Sc: Screen,
    L: Locate + Clone + Send + Sync,
    Cat: Catalog + Send + Sync,
    T: Terms + Send + Sync,
    D: InternServicePort<Instruments = I>,
    Tab: TableServicePort,
    Hosts: FileRelationsServicePort + Send + Sync,
    Indexing: UpfrontFillServicePort + Send + Sync,
    Register: CrossingOriginsServicePort + Send + Sync,
    I: Instruments,
    Open: Fn(St::Store) -> Exec + Send + Sync,
    Exec: RunServicePort<St::Store>,
{
    type Preparation<'a, 'p, H, W>
        = PreparationReader<'a, 'p, Self, H, W>
    where
        Self: 'a,
        H: HostTablesServicePort + 'p,
        W: SourceWordsServicePort + 'p;
    type LanguageOpener<'a, 's>
        = LanguageOpenerWriter<'a, 's, Self, St, L, Exec>
    where
        's: 'a,
        Self: 'a,
        St: 'a,
        L: 'a,
        Exec: 'a;
    type Worker = Exec;
    type Locate = L;
    fn open_core_with_hosts<'s, 'p>(
        &'s self,
        shared: &'s SharedScan<'p, <St::Store as PackTables>::Packed>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, L, Self::Worker>
    where
        'p: 's,
    {
        let frozen = &shared.frozen;
        let seed_start = self.instruments.enter(ScanPoint::OpenSeeded.into());
        let rel_count = Count::from(frozen.catalog.all.len());
        self.instruments.leave(seed_start, &[]);

        let host_start = self.instruments.enter(ScanPoint::OpenHostTables.into());
        let host_buffers = (self.open_worker)(self.stores.worker(share));
        let JobHostMetadata {
            host_sources_by_load,
            host_refusals,
        } = collect_job_host_metadata(frozen, &shared.host_tables, rules);
        self.instruments.leave(host_start, &[]);

        let tree_start = self.instruments.enter(ScanPoint::OpenTree.into());
        let reader_store = self.stores.worker(share);
        let empty_tree = FileColumns::default();
        self.instruments.leave(tree_start, &[]);

        let lazy_opener = if frozen.groups.0.is_empty() {
            None
        } else {
            Some(LazyGroupOpener {
                share,
                shared_hosts: &shared.host_tables,
                host_sources_by_load,
                rel_count,
                opened_languages: FxHashSet::default(),
            })
        };

        ScanScratchCore {
            shared: frozen,
            locator: WorkerLocator {
                locator: self.locate.clone(),
            },
            reader_store,
            host_buffers,
            host_refusals,
            group_host_tables: BTreeMap::new(),
            empty_hosts: BTreeMap::new(),
            groups: BTreeMap::new(),

            lazy_opener,
            empty_tree,
            visit_symbols: Symbols::default(),
            file_field_words: WordSlice::default(),
            position_words: PositionWordBuffer::default(),
            last_distinct_pairs: Count::from(0_usize),
            last_literal_positions: Count::from(0_usize),
            open_counters: frozen.open_counters,
        }
    }
}

impl<W: WalkEngineServicePort> From<(&LanguageName, &W, &CatalogSnapshot)> for ScanVocabulary {
    fn from((name, walk, catalog): (&LanguageName, &W, &CatalogSnapshot)) -> Self {
        let kind_count = usize::from(walk.kind_count());
        let text_kinds: Vec<TextCarriage> = (0_usize..kind_count)
            .map(|idx| walk.spells(KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX))))
            .collect();
        let mut walk_snapshot = LanguageWalkSnapshot {
            node_kinds: walk.vocabulary().node_kinds,
            node_id_demand: walk.node_id_demand(),
            ..LanguageWalkSnapshot::default()
        };
        for &rel in catalog.all {
            if walk.fill_demand(rel) == FillDemand::Wanted {
                let _inserted = walk_snapshot.analysis_relations.insert(rel);
            }
            if walk.includes_expansions(rel) == Expansions::Included {
                let _inserted = walk_snapshot.expansions_included.insert(rel);
            }
            if matches!(walk.coverage(rel), Coverage::Absent(_)) {
                let _inserted = walk_snapshot.absent_coverage.insert(rel);
            }
        }

        Self {
            name: name.clone(),
            declarations: walk.named_declarations(),
            unknowns: walk.unknown_reasons(),
            text_kinds,
            walk: walk_snapshot,
        }
    }
}
