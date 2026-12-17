// ignore: idiomatic.arch/file-length - Cohesive owner preparation and worker opening service combining FileVisitService::share, FileVisitService::open_core, ScanScratch lifecycle, and WorkerLocator helpers.

//! Owner call preparation (`FileVisitService::share`), worker opening
//! (`FileVisitService::open_core`), worker scratch lifecycle, and locator helpers.
use super::interface::{FilePreparationServicePort, FileVisitServicePort};
use super::types::{
    FilePreparation, FrozenScan, GroupKey, GroupPreparation, GroupSharedHosts, GroupWorkerState,
    LazyGroupOpener, PreparedGroup, ReleaseOffset, ReleaseSchedule, ReleaseTurn, ScanScratch,
    ScanScratchCore, ScanScratchSplit, SharedHostTable, SharedHostTables, SharedScan,
    WorkerLocator,
};
use crate::answers::types::AnswerPlace;
use crate::answers::types::AnswerWords;
use crate::host_tables::interface::HostTablesServicePort;
use crate::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as Catalog;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
#[cfg(test)]
use crate::scan::concepts::file_relations::interface::JobHostServicePort as _;
use crate::scan::concepts::file_relations::interface::SharedHostServicePort as _;
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::AbsentWord;
use crate::scan::types::BindingPlace;
use crate::scan::types::OpenCounters;
use crate::scan::types::ScanVocabulary;
use crate::scan::types::{
    FileBytes, FileLanguage, HostSource, JobRules, ScanBinding, ScanInputs, ScanLanguage, ScanPoint,
};
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::types::ScreenPlan;
use crate::screen::types::{ScreenScratch, ScreenTarget};
use core::cmp::Reverse;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::Coverage;
use ryo_operators::prepare::types::BoundSource;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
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
use ryo_programs::bind::types::BindLanguage;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::InputSource;
use ryo_relations::description::types::LanguageName;

use ryo_relations::catalog::types::{Expansions, NameRef, RelationLookup};
use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_relations::terms::types::{Symbol, UnknownReason};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{ByteSpan, CellWord, Count, ReservedWords};
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::locate::types::{Line, LineColumn, Place, PlaceBytes};
use ryo_tree::tree_read::types::{FileColumns, KindBits, Presence};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::Arc;

impl<L> WorkerLocator<L>
where
    L: Locate,
{
    /// Wraps a worker's cloned locator.
    #[must_use = "Store WorkerLocator inside ScanScratchCore."]
    pub(crate) fn new(locator: L) -> Self {
        Self { locator }
    }

    /// Resets cached line starts when advancing to a new file.
    pub(crate) fn next_file(&mut self) {
        self.locator.next_file();
    }

    /// Resolves `span` inside `source_bytes` to its 1-based line and column (`(0, 0)` if invalid).
    #[must_use = "Pass the located AnswerPlace into answer emission."]
    pub(crate) fn place_span(
        &mut self,
        span: ByteSpan,
        source_bytes: FileBytes<'_>,
    ) -> AnswerPlace {
        let raw_bytes: &[u8] = source_bytes.into();
        let end = usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX);
        if end <= raw_bytes.len()
            && let Place::At { line, column } = self
                .locator
                .place_of(PlaceBytes::from(raw_bytes), span.start)
        {
            return AnswerPlace { line, column };
        }
        AnswerPlace {
            line: Line::from(0_u32),
            column: LineColumn::from(0_u32),
        }
    }
}

impl<H> FrozenScan<'_, H> {
    /// Borrows this prepared shared scan state.
    pub(crate) const fn state(&self) -> &Self {
        self
    }
}

impl<'s, S, L, H, W, I, Exec: RunServicePort<S>> ScanScratch<'s, S, L, H, W, I, Exec>
where
    S: Tables,
{
    /// Constructs a new worker scratch from core state, counters, opened workers, and instruments.
    pub(crate) fn from_parts(
        core: Option<ScanScratchCore<'s, S, L, H, Exec>>,
        open_counters: OpenCounters,
        workers: Vec<Option<W>>,
        instruments: I,
    ) -> Self {
        Self {
            core,
            common_demands: FxHashMap::default(),
            open_counters,
            workers,
            instruments,
        }
    }

    /// Splits `self` into disjoint mutable fields so borrowed demands outlive core lending.
    pub(crate) fn split_mut(&mut self) -> ScanScratchSplit<'_, 's, S, L, H, W, Exec> {
        ScanScratchSplit {
            core: &mut self.core,
            common_demands: &mut self.common_demands,
            workers: &mut self.workers,
            open_counters: self.open_counters,
        }
    }

    /// Mutably borrows the core worker state if present.
    pub(crate) fn core_mut(&mut self) -> Option<&mut ScanScratchCore<'s, S, L, H, Exec>> {
        self.core.as_mut()
    }

    /// Temporarily takes ownership of the core worker state.
    pub(crate) fn take_core(&mut self) -> Option<ScanScratchCore<'s, S, L, H, Exec>> {
        self.core.take()
    }

    /// Returns the worker's setup counters observed after `open`.
    #[must_use = "Record open_counters once per worker after open."]
    pub(crate) const fn counters_snapshot(&self) -> OpenCounters {
        self.open_counters
    }
}

impl<S, L, H, W, I, Exec: RunServicePort<S>> ScanScratch<'_, S, L, H, W, I, Exec>
where
    S: Tables,
    I: Instruments,
{
    /// Ends the worker on its opening thread, recording `execute.close` and releasing every held
    /// table back to the pool.
    pub(crate) fn release_scratch(mut self) {
        let close_start = self.instruments.enter(ScanPoint::Close.into());
        if let Some(mut core) = self.core.take() {
            for (_, mut group) in core.groups {
                for table in group.fact_cache {
                    group.buffers.writes().release(table);
                }
                group.buffers.ended();
                group.buffers.request_ended();
            }
            for (_, group_tables) in core.group_host_tables {
                for (_, entry) in group_tables {
                    if let Ok(table) = entry {
                        core.host_buffers.writes().release(table);
                    }
                }
            }
        }
        self.workers.clear();
        self.instruments.leave(close_start, &[]);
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
fn collect_group_bindings(places: &[BindingPlace], inputs: &ScanInputs<'_>) -> GroupBindingInputs {
    let mut worker_rules = Vec::with_capacity(places.len());
    let mut place_to_binding = FxHashMap::default();
    let mut admitted_rules = Vec::new();
    let mut seen_rules = BTreeSet::new();
    let mut host_sources = Vec::new();
    for (dense_idx, &place) in places.iter().enumerate() {
        let binding_num = BindingNumber(Count::from(dense_idx));
        let _old = place_to_binding.insert(place, binding_num);
        if let Some(binding) = inputs.bindings.get(usize::from(place.0)) {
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

/// Result of preparing one compatible `(load, target)` group along with optional shared hosts and
/// precomputed reserved word translations.
struct PreparedGroupWithHosts<P> {
    /// Immutable prepared group metadata, frozen dictionary, and shared reserved words.
    group: PreparedGroup,
    /// Optional once-materialized shared host tables interned into `group.dictionary`'s shared prefix.
    hosts: Option<Arc<GroupSharedHosts<P>>>,
}

/// Constructed sub-service owning call-preparation and worker-opening collaborators.
#[derive(Debug)]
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
    /// Reserves unknown reasons, captures walk coverage/expansions, and interns static kind/field
    /// vocabularies for one target language.
    fn prepare_target_vocab<'p>(
        &self,
        language: FileLanguage,
        languages: &'p [ScanLanguage<'p>],
        catalog: &CatalogSnapshot,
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
        terms: T,
        dictionaries: D,
        table: Tab,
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
            table,
            hosts,
            open_worker,
            instruments,
        }
    }

    /// Prepares one compatible `(load, target)` group: seeds its dictionary (sharing the load's
    /// frozen host dictionary when hosted bindings are present), reserves unknown reasons, interns
    /// kind and fixed field words, binds admitted rules, prepares screens, precomputes reserved
    /// symbol translations, and freezes.
    fn prepare_group(
        &self,
        key: GroupKey,
        places: &[BindingPlace],
        inputs: &ScanInputs<'_>,
        catalog: &CatalogSnapshot,
        load_hosts: Option<&LoadSharedHosts<<St::Store as PackTables>::Packed>>,
    ) -> Option<PreparedGroupWithHosts<<St::Store as PackTables>::Packed>> {
        let bind_start = self.instruments.enter(ScanPoint::ScanBind.into());
        let load = inputs.loads.get(usize::from(key.load))?;
        let collected = collect_group_bindings(places, inputs);
        let (seed_dict, shared_hosts) = match load_hosts {
            Some(hosts) if !collected.host_sources.is_empty() => {
                (&hosts.dictionary, Some(Arc::clone(&hosts.tables)))
            }
            _ => (
                ryo_programs::load::types::ProgramSymbolsView::from(load.programs).0,
                None,
            ),
        };
        let mut dict = self.dictionaries.seeded(seed_dict);
        let absent = AbsentWord::Known(
            ryo_programs::load::types::ProgramAbsentWordView::from(load.programs).0,
        );
        let mut vocab =
            self.prepare_target_vocab(key.language, inputs.languages, catalog, &mut dict);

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
        let screens = self.prepare_screens.prepare_screens(
            load.programs,
            load.requirements,
            &bound,
            &collected.admitted_rules,
            vocab.screen_target,
            &mut dict,
        );

        let mut refusals = FxHashMap::default();
        let mut cut_places = FxHashSet::default();
        let mut crossings = CrossingRegistry::default();
        let mut requirement_bindings = 0_usize;
        for &place in places {
            if let Some(&binding_num) = collected.place_to_binding.get(&place) {
                match ryo_programs::bind::types::BoundReadsView::from((&bound, binding_num)).0 {
                    Ok(_) => {
                        requirement_bindings += 1_usize;
                        if matches!(
                            ryo_programs::bind::types::BoundCutView::from((&bound, binding_num)).0,
                            Ok(RuleCut::Split(_))
                        ) {
                            let _inserted = cut_places.insert(place);
                            self.registrar.register(&mut crossings, &bound, binding_num);
                        }
                    }
                    Err(rule_refusal) => {
                        let _old =
                            refusals.insert(place, BindingRefusal::from(rule_refusal.to_string()));
                    }
                }
            }
        }
        let upfront_index =
            self.upfront
                .build(catalog, &vocab.walk, &bound, Count::from(places.len()));
        let release_schedule = build_release_schedule(&bound, Count::from(places.len()));
        let requirement_programs = ScreenPlan::from(&screens).requirement_programs;
        let reserved = self.build_reserved_words_from_parts(absent, &vocab.reserved_ids, &mut dict);
        let frozen_dict = self.dictionaries.freeze(dict);
        self.instruments.leave(bind_start, &[]);
        Some(PreparedGroupWithHosts {
            group: PreparedGroup {
                bound,
                screens,
                dictionary: frozen_dict,
                absent,
                reserved_ids: vocab.reserved_ids.into_boxed_slice(),
                reserved,
                kind_words: vocab.kind_words,
                fixed_field_words: vocab.fixed_field_words,
                text_kinds: vocab.text_kinds.into_boxed_slice(),
                walk: vocab.walk,
                place_to_binding: collected.place_to_binding,
                refusals,
                cut_places,
                crossings,
                upfront_index,
                release_schedule,
                requirement_bindings: Count::from(requirement_bindings),
                requirement_programs,
            },
            hosts: shared_hosts,
        })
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
        let bound_plan = ryo_programs::bind::types::BoundPlanView::from((bound)).0;
        let demands = ryo_operators::prepare::types::PreparedOverview::from(bound_plan).demands;
        if demands.is_empty() {
            return;
        }
        let mut absent_inputs: FxHashSet<RelationInput> = FxHashSet::default();
        for demand in demands {
            match ryo_programs::bind::types::BoundInputView::from((bound, demand.input)).0 {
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
            if ryo_programs::bind::types::BoundReadsView::from((bound, binding_num))
                .0
                .is_err()
            {
                continue;
            }
            if let Ok(emit) = ryo_programs::bind::types::BoundEmitView::from((bound, binding_num)).0
            {
                pending.push(emit.node);
            }
            while let Some(node_id) = pending.pop() {
                if !visited.insert(node_id) {
                    continue;
                }
                for direct in
                    ryo_operators::prepare::types::RelationInputs::from((bound_plan, node_id))
                {
                    if absent_inputs.contains(&direct.input) {
                        let _prev = walk.input_relations.insert(direct.input, direct.relation);
                    }
                }
                for source in
                    ryo_operators::prepare::types::PreparedNode::from((bound_plan, node_id)).sources
                {
                    if let BoundSource::Node(prior) = source {
                        pending.push(*prior);
                    }
                }
            }
        }
    }

    /// Builds a shared [`ReservedWords`] map from an absent word sentinel, reserved
    /// unknown-reason IDs, and `&self.terms`, interning any missing declared terms into `dict`.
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

    /// Fills job-referenced host tables into each prepared group's base dictionary before freezing it,
    /// guaranteeing exact `TextId` alignment across all files scanned by this worker.
    #[cfg(test)]
    fn open_worker_host_tables<S, H, Exec: RunServicePort<S>>(
        &self,
        shared: &FrozenScan<'_, H>,
        rules: JobRules<'_>,
        rel_count: Count,
        seeded_groups: Vec<SeededGroup<Exec>>,
        host_buffers: &mut Exec,
    ) -> OpenedWorkerHosts<S, Exec>
    where
        S: Tables,
        H: HostTablesServicePort,
    {
        let mut host_sources_by_load: BTreeMap<Count, Vec<HostSource>> = BTreeMap::new();
        let mut all_host_sources: Vec<HostSource> = Vec::new();
        for &place in rules.0 {
            let idx = usize::from(place.0);
            if let Some(binding) = shared.state().bindings.get(idx)
                && !binding.hosted.is_empty()
            {
                host_sources_by_load
                    .entry(binding.load)
                    .or_default()
                    .extend(binding.hosted.iter().copied());
                all_host_sources.extend(binding.hosted.iter().copied());
            }
        }
        let mut groups: BTreeMap<GroupKey, GroupWorkerState<S, Exec>> = BTreeMap::new();
        let mut host_refusals = BTreeMap::new();
        let mut group_host_tables = BTreeMap::new();
        let mut filled_sources: FxHashSet<HostSource> = FxHashSet::default();
        for SeededGroup {
            key,
            buffers,
            reserved,
        } in seeded_groups
        {
            let group_sources = host_sources_by_load
                .get(&key.load)
                .map_or(&[][..], Vec::as_slice);
            let group_dict = shared
                .state()
                .groups
                .get(&key)
                .map(|group| &group.dictionary);
            let empty = || self.dictionaries.layer(&FrozenDictionary::default());
            let dictionary = if group_sources.is_empty() {
                group_dict.map_or_else(empty, |words| self.dictionaries.layer(words))
            } else {
                let mut base_dict =
                    group_dict.map_or_else(empty, |words| self.dictionaries.seeded(words));
                let tables = Hosts::Job::from((
                    &self.hosts,
                    &mut host_buffers.writes(),
                    shared.state().hosted,
                ))
                .fill_job_host_tables(group_sources, &mut base_dict);
                for (&src, res) in &tables {
                    let _inserted = filled_sources.insert(src);
                    if let Err(err) = res {
                        let _entry = host_refusals.entry(src).or_insert_with(|| err.clone());
                    }
                }
                let _old_tables = group_host_tables.insert(key, tables);
                let base_frozen = self.dictionaries.freeze(base_dict);
                self.dictionaries.layer(&base_frozen)
            };
            let _old = groups.insert(
                key,
                GroupWorkerState {
                    buffers,
                    dictionary,
                    fact_cache: FileFactCache::from(rel_count),
                    file_word_cache: WordTranslationCache::default(),
                    named_word_cache: WordTranslationCache::default(),
                    reserved,
                    answer_words: AnswerWords::default(),
                    screen_scratch: ScreenScratch::default(),
                    lines_interned: Presence::Absent,
                },
            );
        }
        let ungrouped_sources: Vec<HostSource> = all_host_sources
            .into_iter()
            .filter(|src| !filled_sources.contains(src))
            .collect();
        if !ungrouped_sources.is_empty() {
            let mut scratch_dict = self.dictionaries.layer(&FrozenDictionary::default());
            let extra = Hosts::Job::from((
                &self.hosts,
                &mut host_buffers.writes(),
                shared.state().hosted,
            ))
            .fill_job_host_tables(&ungrouped_sources, &mut scratch_dict);
            for (src, res) in extra {
                match res {
                    Ok(table) => host_buffers.writes().release(table),
                    Err(err) => {
                        let _entry = host_refusals.entry(src).or_insert(err);
                    }
                }
            }
        }
        OpenedWorkerHosts {
            groups,
            host_refusals,
            group_host_tables,
        }
    }
}

/// Seeded per-group buffers and unfrozen dictionary assembled before filling group host tables.
#[cfg(test)]
struct SeededGroup<Exec> {
    /// Target group key.
    key: GroupKey,
    /// Opened operator buffers for this group.
    buffers: Exec,
    /// Shared reserved symbol translations built against `group.dictionary`.
    reserved: ReservedWords,
}

/// Completed per-group worker states and aligned host tables returned by [`open_worker_host_tables`].
#[cfg(test)]
struct OpenedWorkerHosts<S, Exec: RunServicePort<S>>
where
    S: Tables,
{
    /// Finalized per-group worker states with host text cells frozen in each group's base dictionary.
    groups: BTreeMap<GroupKey, GroupWorkerState<S, Exec>>,
    /// Per-source refusal entries for demand-time refusal resolution.
    host_refusals: BTreeMap<HostSource, FileRefusal>,
    /// Owned per-group host tables (single owner) released back to `host_buffers` on worker close.
    group_host_tables: BTreeMap<GroupKey, BTreeMap<HostSource, Result<S::Table, FileRefusal>>>,
}

/// Per-load deduplicated host sources and eager demand-time host refusals for one worker job.
struct JobHostMetadata {
    /// Deduplicated host sources referenced by the job, grouped by load ordinal.
    host_sources_by_load: BTreeMap<Count, Box<[HostSource]>>,
    /// Host fill refusals surfaced immediately for demand checks before any group opens.
    host_refusals: BTreeMap<HostSource, FileRefusal>,
}

/// Collects deduplicated job-referenced host sources per load and eager demand-time host refusals
/// from once-materialized [`SharedHostTables`] without opening any per-language worker groups yet.
fn collect_job_host_metadata<P, H>(
    shared: &FrozenScan<'_, H>,
    shared_hosts: &SharedHostTables<P>,
    rules: JobRules<'_>,
) -> JobHostMetadata {
    let mut by_load_vec: BTreeMap<Count, Vec<HostSource>> = BTreeMap::new();
    let mut all_host_sources: Vec<HostSource> = Vec::new();
    for &place in rules.0 {
        let idx = usize::from(place.0);
        if let Some(binding) = shared.state().bindings.get(idx)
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
        host_refusals,
    }
}

/// Recursively collects step ordinals referenced by a [`NodeDemand`] tree.
fn collect_demand_nodes(
    bound: &BoundPrograms,
    binding: BindingNumber,
    demand: &NodeDemand,
    out: &mut Vec<PlanNodeId>,
) {
    match demand {
        NodeDemand::Column { step, .. } => {
            if let Ok(node) =
                ryo_programs::bind::types::BoundNodeView::from((bound, binding, *step)).0
            {
                out.push(node);
            }
        }
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => collect_demand_nodes(bound, binding, inner, out),
        NodeDemand::Union(parts) => {
            for part in parts {
                collect_demand_nodes(bound, binding, part, out);
            }
        }
    }
}

/// Precomputes the static `[first_turn..=last_turn]` liveness intervals, CSR release schedule,
/// and deterministic linear-scan [`ryo_operators::run::types::SlotColoring`] for every per-file plan node in
/// `bound`.
fn build_release_schedule(bound: &BoundPrograms, binding_count: Count) -> ReleaseSchedule {
    let count = usize::from(binding_count);
    let plan = ryo_programs::bind::types::BoundPlanView::from((bound)).0;
    let total_nodes =
        usize::from(ryo_operators::prepare::types::PreparedOverview::from(plan).node_count);
    if count <= 1_usize || total_nodes == 0_usize {
        return ReleaseSchedule::default();
    }

    let mut first_turn: Vec<Option<ReleaseTurn>> = vec![None; total_nodes];
    let mut last_turn: Vec<Option<ReleaseTurn>> = vec![None; total_nodes];
    let mut visited_turn: Vec<usize> = vec![usize::MAX; total_nodes];
    let mut stack: Vec<PlanNodeId> = Vec::new();

    for turn in 0..count {
        let binding_num = BindingNumber(Count::from(turn));
        if ryo_programs::bind::types::BoundReadsView::from((bound, binding_num))
            .0
            .is_err()
        {
            continue;
        }
        stack.clear();
        let Ok(cut) = ryo_programs::bind::types::BoundCutView::from((bound, binding_num)).0 else {
            continue;
        };
        match cut {
            RuleCut::FileLocal => {
                if let Ok(emit) =
                    ryo_programs::bind::types::BoundEmitView::from((bound, binding_num)).0
                {
                    stack.push(emit.node);
                }
            }
            RuleCut::Split(cut) => {
                for crossing in &cut.crossing {
                    if let Ok(node) = ryo_programs::bind::types::BoundNodeView::from((
                        bound,
                        binding_num,
                        crossing.step,
                    ))
                    .0
                    {
                        stack.push(node);
                    }
                    match &crossing.bound {
                        CrossingBound::All => {}
                        CrossingBound::BelowAncestorDomain(step) => {
                            if let Ok(node) = ryo_programs::bind::types::BoundNodeView::from((
                                bound,
                                binding_num,
                                *step,
                            ))
                            .0
                            {
                                stack.push(node);
                            }
                        }
                        CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => {
                            collect_demand_nodes(bound, binding_num, nodes, &mut stack);
                        }
                    }
                }
            }
            RuleCut::ProjectOnly => continue,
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
            for &src in ryo_operators::prepare::types::PreparedNode::from((plan, nid)).inputs {
                stack.push(src);
            }
            for src in ryo_operators::prepare::types::PreparedNode::from((plan, nid)).sources {
                if let BoundSource::Node(prior) = src {
                    stack.push(*prior);
                }
            }
        }
    }

    let coloring = compute_slot_coloring(plan, &first_turn, &last_turn);
    pack_release_schedule(plan, &last_turn, binding_count, coloring)
}

/// Deterministic O(N log N) linear-scan register allocator assigning reusable physical
/// [`ryo_operators::run::types::FrameSlot`]s to per-file plan nodes with disjoint `[first_turn..=last_turn]`
/// intervals.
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
            && ryo_operators::prepare::types::PreparedNode::from((plan, PlanNodeId::from(raw)))
                .scope
                == StepScope::PerFile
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
            && ryo_operators::prepare::types::PreparedNode::from((plan, PlanNodeId::from(raw)))
                .scope
                == StepScope::PerFile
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
            if ryo_operators::prepare::types::PreparedNode::from((plan, nid)).scope
                == StepScope::PerFile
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

pub struct Preparing<'a, 'p, H, V> {
    visit: &'a V,
    hosted: &'p [H],
}
impl<'a, 'p, H, V> From<(&'a V, &'p [H])> for Preparing<'a, 'p, H, V> {
    fn from((visit, hosted): (&'a V, &'p [H])) -> Self {
        Self { visit, hosted }
    }
}
impl<
    'a,
    'p,
    H: HostTablesServicePort + 'p,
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
    Exec,
>
    Preparing<
        'a,
        'p,
        H,
        FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>,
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
    /// Materializes every target-referenced host table once per load so all sibling language
    /// groups share one frozen host dictionary and one packed host table set.
    fn build_shared_hosts_by_load(
        &self,
        inputs: &ScanInputs<'_>,
        share_store: &mut Option<St::Store>,
        filled_sources: &mut FxHashSet<HostSource>,
    ) -> BTreeMap<Count, LoadSharedHosts<<St::Store as PackTables>::Packed>>
    where
        H: HostTablesServicePort,
    {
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
        let mut shared_by_load = BTreeMap::new();
        for (load_ord, sources) in load_host_sources {
            let Some(load) = inputs.loads.get(usize::from(load_ord)) else {
                continue;
            };
            let store = share_store
                .get_or_insert_with(|| self.visit.stores.worker(WorkerShare(Count::from(1))));
            let mut load_dict = self
                .visit
                .dictionaries
                .seeded(ryo_programs::load::types::ProgramSymbolsView::from(load.programs).0);
            let packed = Hosts::Shared::from((&self.visit.hosts, &mut *store, self.hosted))
                .fill_shared_host_tables(&sources, &mut load_dict);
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
            let frozen_host_dict = self.visit.dictionaries.freeze(load_dict);
            let _prev = shared_by_load.insert(
                load_ord,
                LoadSharedHosts {
                    dictionary: frozen_host_dict,
                    tables: Arc::new(GroupSharedHosts(mapped)),
                },
            );
        }
        shared_by_load
    }

    /// Materializes host sources referenced only by ungrouped bindings once to capture any refusals.
    fn collect_ungrouped_host_refusals(
        &self,
        bindings: &[ScanBinding],
        filled_sources: &FxHashSet<HostSource>,
        share_store: &mut Option<St::Store>,
    ) -> BTreeMap<HostSource, FileRefusal>
    where
        H: HostTablesServicePort,
    {
        let mut ungrouped_sources: Vec<HostSource> = Vec::new();
        for binding in bindings {
            for &src in &binding.hosted {
                if !filled_sources.contains(&src) {
                    ungrouped_sources.push(src);
                }
            }
        }
        let mut ungrouped_refusals = BTreeMap::new();
        if !ungrouped_sources.is_empty() {
            let store = share_store
                .get_or_insert_with(|| self.visit.stores.worker(WorkerShare(Count::from(1))));
            let mut scratch_dict = self.visit.dictionaries.layer(&FrozenDictionary::default());
            let extra = Hosts::Shared::from((&self.visit.hosts, &mut *store, self.hosted))
                .fill_shared_host_tables(&ungrouped_sources, &mut scratch_dict);
            for (src, res) in extra {
                if let Err(err) = res {
                    let _entry = ungrouped_refusals.entry(src).or_insert(err);
                }
            }
        }
        ungrouped_refusals
    }
}
impl<
    'a,
    'p,
    H: HostTablesServicePort + 'p,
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
    Exec,
> FilePreparationServicePort<'p, St, H>
    for Preparing<
        'a,
        'p,
        H,
        FileVisitService<St, B, Sc, L, Cat, T, D, Tab, I, Hosts, Open, Indexing, Register>,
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
    #[cfg(test)]
    fn share(self, inputs: ScanInputs<'p>) -> FrozenScan<'p, H> {
        let share_start = self.visit.instruments.enter(ScanPoint::Share.into());
        let snapshot = self.visit.catalog.capture();
        let mut groups: BTreeMap<GroupKey, PreparedGroup> = BTreeMap::new();
        let mut target_languages: FxHashSet<FileLanguage> = FxHashSet::default();
        let mut cut_bindings: FxHashSet<BindingPlace> = FxHashSet::default();
        let mut total_bindings = 0_usize;
        let mut total_programs = 0_usize;
        let mut total_bound_proofs = 0_usize;

        for target in inputs.targets {
            let _inserted = target_languages.insert(target.language);
            let mut by_load: BTreeMap<Count, Vec<BindingPlace>> = BTreeMap::new();
            for &place in target.bindings {
                let idx = usize::from(place.0);
                if let Some(binding) = inputs.bindings.get(idx) {
                    by_load.entry(binding.load).or_default().push(place);
                }
            }
            for (load, places) in by_load {
                let key = GroupKey {
                    load,
                    language: target.language,
                };
                if let Some(PreparedGroupWithHosts { group, .. }) = self
                    .visit
                    .prepare_group(key, &places, &inputs, &snapshot, None)
                {
                    total_bindings += usize::from(group.requirement_bindings);
                    total_programs += usize::from(group.requirement_programs);
                    total_bound_proofs +=
                        usize::from(ScreenPlan::from(&group.screens).certified_roots);
                    cut_bindings.extend(group.cut_places.iter().copied());
                    let _old = groups.insert(key, group);
                }
            }
        }

        mark_unadmitted_cut_bindings(
            Count::from(inputs.bindings.len()),
            &groups,
            &mut cut_bindings,
        );

        self.visit.instruments.leave(share_start, &[]);
        FrozenScan {
            bindings: inputs.bindings,
            languages: inputs.languages,
            paths: inputs.paths,
            hosted: self.hosted,
            catalog: snapshot,
            groups,
            target_languages,
            cut_bindings,
            open_counters: OpenCounters {
                requirement_bindings: Count::from(total_bindings),
                requirement_programs: Count::from(total_programs),
                bound_proofs: Count::from(total_bound_proofs),
            },
        }
    }
    fn share_with_hosts(
        self,
        inputs: ScanInputs<'p>,
    ) -> SharedScan<'p, H, <St::Store as PackTables>::Packed> {
        let share_start = self.visit.instruments.enter(ScanPoint::Share.into());
        let snapshot = self.visit.catalog.capture();
        let mut groups: BTreeMap<GroupKey, PreparedGroup> = BTreeMap::new();
        let mut target_languages: FxHashSet<FileLanguage> = FxHashSet::default();
        let mut cut_bindings: FxHashSet<BindingPlace> = FxHashSet::default();
        let mut host_groups: BTreeMap<
            GroupKey,
            Arc<GroupSharedHosts<<St::Store as PackTables>::Packed>>,
        > = BTreeMap::new();
        let mut filled_sources: FxHashSet<HostSource> = FxHashSet::default();
        let mut share_store: Option<St::Store> = None;
        let mut total_bindings = 0_usize;
        let mut total_programs = 0_usize;
        let mut total_bound_proofs = 0_usize;

        let shared_by_load =
            self.build_shared_hosts_by_load(&inputs, &mut share_store, &mut filled_sources);

        for target in inputs.targets {
            let _inserted = target_languages.insert(target.language);
            let mut by_load: BTreeMap<Count, Vec<BindingPlace>> = BTreeMap::new();
            for &place in target.bindings {
                let idx = usize::from(place.0);
                if let Some(binding) = inputs.bindings.get(idx) {
                    by_load.entry(binding.load).or_default().push(place);
                }
            }
            for (load, places) in by_load {
                let key = GroupKey {
                    load,
                    language: target.language,
                };
                let prepared = self.visit.prepare_group(
                    key,
                    &places,
                    &inputs,
                    &snapshot,
                    shared_by_load.get(&load),
                );
                if let Some(PreparedGroupWithHosts {
                    group,
                    hosts: shared_hosts,
                }) = prepared
                {
                    total_bindings += usize::from(group.requirement_bindings);
                    total_programs += usize::from(group.requirement_programs);
                    total_bound_proofs +=
                        usize::from(ScreenPlan::from(&group.screens).certified_roots);
                    cut_bindings.extend(group.cut_places.iter().copied());
                    let _old = groups.insert(key, group);
                    if let Some(tables) = shared_hosts {
                        let _old_hosts = host_groups.insert(key, tables);
                    }
                }
            }
        }
        mark_unadmitted_cut_bindings(
            Count::from(inputs.bindings.len()),
            &groups,
            &mut cut_bindings,
        );
        drop(shared_by_load);

        let ungrouped_refusals = self.collect_ungrouped_host_refusals(
            inputs.bindings,
            &filled_sources,
            &mut share_store,
        );
        drop(share_store);

        self.visit.instruments.leave(share_start, &[]);
        SharedScan {
            frozen: FrozenScan {
                bindings: inputs.bindings,
                languages: inputs.languages,
                paths: inputs.paths,
                hosted: self.hosted,
                catalog: snapshot,
                groups,
                target_languages,
                cut_bindings,
                open_counters: OpenCounters {
                    requirement_bindings: Count::from(total_bindings),
                    requirement_programs: Count::from(total_programs),
                    bound_proofs: Count::from(total_bound_proofs),
                },
            },
            host_tables: SharedHostTables {
                groups: host_groups,
                ungrouped_refusals,
            },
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
    type Preparation<'a, 'p, H>
        = Preparing<'a, 'p, H, Self>
    where
        Self: 'a,
        H: HostTablesServicePort + 'p;
    type Worker = Exec;
    type Locate = L;
    #[cfg(test)]
    fn open_core<'s, 'p, H>(
        &self,
        shared: &'s FrozenScan<'p, H>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, L, H, Self::Worker>
    where
        'p: 's,
        H: HostTablesServicePort,
    {
        let seed_start = self.instruments.enter(ScanPoint::OpenSeeded.into());
        let rel_count = Count::from(shared.state().catalog.all.len());
        let mut seeded_groups = Vec::with_capacity(shared.state().groups.len());
        for (&key, group) in &shared.state().groups {
            let buffers = (self.open_worker)(self.stores.worker(share));
            seeded_groups.push(SeededGroup {
                key,
                buffers,
                reserved: group.reserved.clone(),
            });
        }
        self.instruments.leave(seed_start, &[]);

        let host_start = self.instruments.enter(ScanPoint::OpenHostTables.into());
        let mut host_buffers = (self.open_worker)(self.stores.worker(share));
        let opened_hosts = self.open_worker_host_tables(
            shared,
            rules,
            rel_count,
            seeded_groups,
            &mut host_buffers,
        );
        self.instruments.leave(host_start, &[]);

        let tree_start = self.instruments.enter(ScanPoint::OpenTree.into());
        let reader_store = self.stores.worker(share);
        let empty_tree = FileColumns::default();
        self.instruments.leave(tree_start, &[]);

        ScanScratchCore {
            shared,
            locator: WorkerLocator::new(self.locate.clone()),
            reader_store,
            host_buffers,
            host_refusals: opened_hosts.host_refusals,
            group_host_tables: opened_hosts.group_host_tables,
            empty_hosts: BTreeMap::new(),
            groups: opened_hosts.groups,

            lazy_opener: None,
            empty_tree,
            visit_symbols: Symbols::default(),
            file_field_words: WordSlice::default(),
            position_words: Vec::new(),
            last_distinct_pairs: Count::from(0_usize),
            last_literal_positions: Count::from(0_usize),
            open_counters: shared.state().open_counters,
        }
    }
    fn open_core_with_hosts<'s, 'p, H>(
        &'s self,
        shared: &'s SharedScan<'p, H, <St::Store as PackTables>::Packed>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, L, H, Self::Worker>
    where
        'p: 's,
        H: HostTablesServicePort,
    {
        let frozen = &shared.frozen;
        let seed_start = self.instruments.enter(ScanPoint::OpenSeeded.into());
        let rel_count = Count::from(frozen.state().catalog.all.len());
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

        let group_count = frozen.state().groups.len();
        let mut spare_buffers = Vec::with_capacity(group_count);
        for _ in 0_usize..group_count {
            spare_buffers.push((self.open_worker)(self.stores.worker(share)));
        }
        let lazy_opener = LazyGroupOpener {
            spare_buffers,
            shared_hosts: &shared.host_tables,
            host_sources_by_load,
            rel_count,
            opened_languages: FxHashSet::default(),
        };

        ScanScratchCore {
            shared: frozen,
            locator: WorkerLocator::new(self.locate.clone()),
            reader_store,
            host_buffers,
            host_refusals,
            group_host_tables: BTreeMap::new(),
            empty_hosts: BTreeMap::new(),
            groups: BTreeMap::new(),

            lazy_opener: Some(lazy_opener),
            empty_tree,
            visit_symbols: Symbols::default(),
            file_field_words: WordSlice::default(),
            position_words: Vec::new(),
            last_distinct_pairs: Count::from(0_usize),
            last_literal_positions: Count::from(0_usize),
            open_counters: frozen.state().open_counters,
        }
    }
    fn ensure_language_groups_opened<H>(
        &self,
        core: &mut ScanScratchCore<'_, St::Store, L, H, Self::Worker>,
        language: FileLanguage,
    ) {
        let Some(opener) = core.lazy_opener.as_mut() else {
            return;
        };
        if !opener.opened_languages.insert(language) {
            return;
        }
        let matching_keys: Vec<GroupKey> = core
            .shared
            .state()
            .groups
            .keys()
            .copied()
            .filter(|key| key.language == language)
            .collect();
        for key in matching_keys {
            let Some(group) = core.shared.state().groups.get(&key) else {
                continue;
            };
            let Some(buffers) = opener.spare_buffers.pop() else {
                continue;
            };
            let dictionary = self.dictionaries.layer(&group.dictionary);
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
                            let prepared = core.host_buffers.writes().prepare(&shared_table.shape);
                            core.host_buffers
                                .writes()
                                .population(&prepared, &[&shared_table.packed])
                                .map_err(FileRefusal::Table)
                        }
                        Err(err) => Err(err.clone()),
                    };
                    let _old = tables.insert(src, res);
                }
                if !tables.is_empty() {
                    let _old_tables = core.group_host_tables.insert(key, tables);
                }
            }
            let _old = core.groups.insert(
                key,
                GroupWorkerState {
                    buffers,
                    dictionary,
                    fact_cache: FileFactCache::from(opener.rel_count),
                    file_word_cache: WordTranslationCache::default(),
                    named_word_cache: WordTranslationCache::default(),
                    reserved,
                    answer_words: AnswerWords::default(),
                    screen_scratch: ScreenScratch::default(),
                    lines_interned: Presence::Absent,
                },
            );
        }
        if opener.spare_buffers.is_empty() {
            core.lazy_opener = None;
        }
    }
}

impl<W: WalkEngineServicePort> From<(&LanguageName, &W, &CatalogSnapshot)> for ScanVocabulary {
    fn from((name, walk, catalog): (&LanguageName, &W, &CatalogSnapshot)) -> Self {
        let kind_count = usize::from(walk.kind_count());
        let text_kinds: Vec<TextCarriage> = (0_usize..kind_count)
            .map(|idx| walk.spells(KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX))))
            .collect();
        let mut walk_snapshot = LanguageWalkSnapshot::default();
        for &rel in catalog.all {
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
