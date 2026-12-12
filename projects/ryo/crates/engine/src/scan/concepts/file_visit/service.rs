// ignore: idiomatic.arch/file-length - Cohesive owner preparation and worker opening service combining FileVisitService::share, FileVisitService::open_core, ScanScratch lifecycle, WorkerLocator helpers, and file demand resolution.

//! Owner call preparation (`FileVisitService::share`), worker opening
//! (`FileVisitService::open_core`), worker scratch lifecycle, locator helpers, and demand resolution.

use super::types::{
    FileDemand, FrozenScan, GroupKey, GroupSharedHosts, GroupWorkerState, InitialRefusal,
    LazyGroupOpener, PreparedGroup, ReleaseSchedule, ScanScratch, ScanScratchCore,
    ScanScratchSplit, SelectionKey, SharedHostTable, SharedHostTables, SharedScan, WorkerLocator,
};
use crate::scan::concepts::answers::types::{AbsentWord, AnswerPlace, AnswerText, AnswerWords};
use crate::scan::concepts::crossing_origins::service::CrossingRegistrar;
use crate::scan::concepts::crossing_origins::types::CrossingRegistry;
use crate::scan::concepts::file_inputs::types::{FileFactCache, WordSlice};
use crate::scan::concepts::file_relations::interface::HostTables;
#[cfg(test)]
use crate::scan::concepts::file_relations::service::fill_job_host_tables;
use crate::scan::concepts::file_relations::service::{ScanCatalog, fill_shared_host_tables};
use crate::scan::concepts::file_relations::types::{
    CatalogSnapshot, LanguageWalkSnapshot, WordTranslationCache,
};
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::concepts::upfront_fill::service::UpfrontIndexer;
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{
    EnabledRules, FileBytes, FileLanguage, HostSource, JobRules, ScanBinding, ScanInputs,
    ScanLanguage, ScanPoint,
};
use crate::screen::interface::Screen;
use crate::screen::types::{ScreenScratch, ScreenTarget};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{Coverage, FileRelation};
use ryo_operators::{BoundSource, PlanNodeId, RelationInput, RuleOrdinal, StepScope, TextCarriage};
use ryo_plan::{BindingNumber, CrossingBound, NodeDemand, RuleCut, WorkerRule};
use ryo_programs::{Bind, BindLanguage, BindRequest, InputSource, TreeNeed};
use ryo_relations::{Catalog, Expansions, NameRef, RelationLookup, Terms};
use ryo_symbols::{Intern as _, TextBytes};
use ryo_table::{
    ByteSpan, CellWord, Count, PackTables, ReservedWords, StoreFactory, Tables, WorkerShare,
};
use ryo_tree::{FileTree, KindBits, Line, LineColumn, Locate, Place, PlaceBytes, Presence};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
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

impl<S, L, H> ScanScratchCore<'_, S, L, H>
where
    S: Tables,
{
    /// Lazily opens every prepared group matching `language` and attaches its shared host tables
    /// on the worker's first visit to a file of that language.
    pub(crate) fn ensure_language_groups_opened(&mut self, language: FileLanguage) {
        let Some(opener) = self.lazy_opener.as_mut() else {
            return;
        };
        if !opener.opened_languages.insert(language) {
            return;
        }
        let matching_keys: Vec<GroupKey> = self
            .shared
            .state()
            .groups
            .keys()
            .copied()
            .filter(|key| key.language == language)
            .collect();
        for key in matching_keys {
            let Some(group) = self.shared.state().groups.get(&key) else {
                continue;
            };
            let Some(buffers) = opener.spare_buffers.pop() else {
                continue;
            };
            let dictionary = ryo_symbols::intern::service::layer(&group.dictionary);
            let reserved = group.reserved.clone();
            if let Some(group_sources) = opener.host_sources_by_load.get(&key.load)
                && !group_sources.is_empty()
                && let Some(shared_group) = opener.shared_hosts.groups.get(&key)
            {
                let mut tables: BTreeMap<HostSource, Result<S::Table, FileRefusal>> =
                    BTreeMap::new();
                for &src in group_sources {
                    let Some(entry) = shared_group.0.get(&src) else {
                        continue;
                    };
                    let res = match entry {
                        Ok(shared_table) => {
                            let prepared = ryo_operators::run::service::prepare(
                                &mut self.host_buffers,
                                &shared_table.shape,
                            );
                            ryo_operators::run::service::population(
                                &mut self.host_buffers,
                                &prepared,
                                &[&shared_table.packed],
                            )
                            .map_err(FileRefusal::Table)
                        }
                        Err(err) => Err(err.clone()),
                    };
                    let _old = tables.insert(src, res);
                }
                if !tables.is_empty() {
                    let _old_tables = self.group_host_tables.insert(key, tables);
                }
            }
            let _old = self.groups.insert(
                key,
                GroupWorkerState {
                    buffers,
                    dictionary,
                    fact_cache: FileFactCache::new(opener.rel_count),
                    file_word_cache: WordTranslationCache::default(),
                    named_word_cache: WordTranslationCache::default(),
                    reserved,
                    answer_words: AnswerWords::new(),
                    screen_scratch: ScreenScratch::default(),
                    lines_interned: Presence::Absent,
                },
            );
        }
        if opener.spare_buffers.is_empty() {
            self.lazy_opener = None;
        }
    }
}

impl<'s, S, L, H, W, I> ScanScratch<'s, S, L, H, W, I>
where
    S: Tables,
{
    /// Constructs a new worker scratch from core state, counters, opened workers, and instruments,
    /// materializing any pending lazy language groups recorded during `resolve_file_demand`.
    pub(crate) fn from_parts(
        mut core: Option<ScanScratchCore<'s, S, L, H>>,
        open_counters: OpenCounters,
        workers: Vec<Option<W>>,
        instruments: I,
    ) -> Self {
        if let Some(core_ref) = core.as_mut()
            && let Some(language) = core_ref.pending_language.take()
        {
            core_ref.ensure_language_groups_opened(language);
        }
        Self {
            core,
            common_demands: FxHashMap::default(),
            open_counters,
            workers,
            instruments,
        }
    }

    /// Splits `self` into disjoint mutable fields so borrowed demands outlive core lending.
    pub(crate) fn split_mut(&mut self) -> ScanScratchSplit<'_, 's, S, L, H, W> {
        ScanScratchSplit {
            core: &mut self.core,
            common_demands: &mut self.common_demands,
            workers: &mut self.workers,
            open_counters: self.open_counters,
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

    /// Returns the worker's setup counters observed after `open`.
    #[must_use = "Record open_counters once per worker after open."]
    pub(crate) const fn counters_snapshot(&self) -> OpenCounters {
        self.open_counters
    }
}

impl<S, L, H, W, I> ScanScratch<'_, S, L, H, W, I>
where
    S: Tables,
    I: Instruments,
{
    /// Ends the worker on its opening thread, recording `execute.close` and releasing every held
    /// table back to the pool.
    pub(crate) fn release_scratch(mut self) {
        let close_start = self.instruments.enter(ScanPoint::Close.into());
        if let Some(mut core) = self.core.take() {
            for group in core.groups.values_mut() {
                group.fact_cache.release_all(&mut group.buffers);
                ryo_operators::run::service::ended(&mut group.buffers);
                ryo_operators::run::service::request_ended(&mut group.buffers);
            }
            for (_, group_tables) in core.group_host_tables {
                for (_, entry) in group_tables {
                    if let Ok(table) = entry {
                        ryo_operators::run::service::release(&mut core.host_buffers, table);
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
    reserved_ids: Vec<ryo_symbols::TextId>,
    /// Interned static kind words indexed by `KindBits`.
    kind_words: WordSlice,
    /// Interned fixed field words indexed by `FieldCode`.
    fixed_field_words: WordSlice,
    /// Per-kind text carriage flags.
    text_kinds: Vec<TextCarriage>,
    /// Static per-language walk metadata.
    walk: LanguageWalkSnapshot,
}

/// Reserves unknown reasons, captures walk coverage/expansions, and interns static kind/field
/// vocabularies for one target language.
fn prepare_target_vocab<'p>(
    language: FileLanguage,
    languages: &'p [ScanLanguage<'p>],
    catalog: &CatalogSnapshot,
    dict: &mut ryo_symbols::Dictionary,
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
    let walk = lang.connection.walk();
    let mut reserved_ids = Vec::new();
    for reason in walk.unknown_reasons() {
        let spelling: &str = reason.text.into();
        let id = dict.reserve(TextBytes::from(spelling.as_bytes()));
        reserved_ids.push(id);
    }
    let kind_ids: Vec<_> = lang
        .screen
        .kinds
        .iter()
        .map(|name| dict.intern(TextBytes::from(<&str>::from(*name).as_bytes())))
        .collect();
    let field_ids: Vec<_> = lang
        .screen
        .fields
        .iter()
        .map(|name| dict.intern(TextBytes::from(<&str>::from(*name).as_bytes())))
        .collect();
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
    TargetLanguageVocab {
        bind_lang: BindLanguage::Claimed(lang.linked),
        screen_target: ScreenTarget::Claimed(lang.screen),
        reserved_ids,
        kind_words: WordSlice::from_ids(kind_ids),
        fixed_field_words: WordSlice::from_ids(field_ids),
        text_kinds,
        walk: walk_snapshot,
    }
}

/// Collected binding inputs, dense binding ordinals, and referenced host sources for one group.
struct GroupBindingInputs {
    /// Worker rules passed to `Bind::bind`.
    worker_rules: Vec<WorkerRule>,
    /// Mapping from canonical [`BindingPlace`] to dense group [`BindingNumber`].
    place_to_binding: FxHashMap<BindingPlace, BindingNumber>,
    /// Unique admitted rule ordinals in first-occurrence order.
    admitted_rules: Vec<RuleOrdinal>,
    /// Host sources referenced by bindings in this group.
    host_sources: Vec<HostSource>,
}

/// Collects dense bindings, admitted rule ordinals, and referenced host sources for one group.
fn collect_group_bindings<H>(
    places: &[BindingPlace],
    inputs: &ScanInputs<'_, H>,
) -> GroupBindingInputs {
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
    dictionary: ryo_symbols::FrozenDictionary,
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
pub(crate) struct FileVisitService<St, B, Sc, L, Cat, T, I> {
    /// Table store factory creating per-worker stores.
    stores: St,
    /// Program binder run per compatible load and target during `share`.
    bind: B,
    /// Shared screen preparer run per compatible load and target during `share`.
    prepare_screens: Sc,
    /// Template locator cloned once per worker during `open`.
    locate: L,
    /// Static relation catalog metadata captured once during `share`.
    catalog: ScanCatalog<Cat, I>,
    /// Per-group upfront relation index builder.
    upfront: UpfrontIndexer<I>,
    /// Split-binding crossing registration.
    registrar: CrossingRegistrar<I>,
    /// Static declared and unknown symbol terms.
    terms: T,
    /// Measuring adapter.
    instruments: I,
}

impl<St, B, Sc, L, Cat, T, I> FileVisitService<St, B, Sc, L, Cat, T, I>
where
    St: StoreFactory,
    B: Bind,
    Sc: Screen,
    L: Locate + Clone,
    Cat: Catalog,
    T: Terms,
    I: Instruments,
{
    /// Constructs a [`FileVisitService`] owning its call-preparation and worker-open collaborators.
    #[must_use = "Store FileVisitService inside ScanService."]
    pub(crate) fn new(
        stores: St,
        bind: B,
        prepare_screens: Sc,
        locate: L,
        catalog: Cat,
        terms: T,
        instruments: I,
    ) -> Self {
        Self {
            stores,
            bind,
            prepare_screens,
            locate,
            catalog: ScanCatalog::new(catalog, instruments.clone()),
            upfront: UpfrontIndexer::new(instruments.clone()),
            registrar: CrossingRegistrar::new(instruments.clone()),
            terms,
            instruments,
        }
    }

    /// Prepares one compatible `(load, target)` group: seeds its dictionary (sharing the load's
    /// frozen host dictionary when hosted bindings are present), reserves unknown reasons, interns
    /// kind and fixed field words, binds admitted rules, prepares screens, precomputes reserved
    /// symbol translations, and freezes.
    fn prepare_group<H>(
        &self,
        key: GroupKey,
        places: &[BindingPlace],
        inputs: &ScanInputs<'_, H>,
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
            _ => (ryo_programs::symbols(load.programs), None),
        };
        let mut dict = ryo_symbols::intern::service::seeded(seed_dict);
        let absent = AbsentWord::Known(ryo_programs::absent_word(load.programs));
        let mut vocab = prepare_target_vocab(key.language, inputs.languages, catalog, &mut dict);

        let bound = self.bind.bind(
            load.programs,
            BindRequest {
                language: vocab.bind_lang,
                bindings: &collected.worker_rules,
                kind_words: vocab.kind_words.as_slice(),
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
                match ryo_programs::reads(&bound, binding_num) {
                    Ok(_) => {
                        requirement_bindings += 1_usize;
                        if matches!(
                            ryo_programs::bound_cut(&bound, binding_num),
                            RuleCut::Split(_)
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
        let requirement_programs = screens.requirement_programs();
        let reserved = self.build_reserved_words_from_parts(absent, &vocab.reserved_ids, &mut dict);
        let frozen_dict = ryo_symbols::intern::service::freeze(dict);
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
        bound: &ryo_programs::BoundPrograms,
        places: &[BindingPlace],
        place_to_binding: &FxHashMap<BindingPlace, BindingNumber>,
        walk: &mut LanguageWalkSnapshot,
    ) {
        let bound_plan = ryo_programs::bound_plan(bound);
        let demands = ryo_operators::prepare::service::demands(bound_plan);
        if demands.is_empty() {
            return;
        }
        let mut absent_inputs: FxHashSet<RelationInput> = FxHashSet::default();
        for demand in demands {
            match ryo_programs::input(bound, demand.input) {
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
            if ryo_programs::reads(bound, binding_num).is_err() {
                continue;
            }
            pending.push(ryo_programs::bound_emit(bound, binding_num).node);
            while let Some(node_id) = pending.pop() {
                if !visited.insert(node_id) {
                    continue;
                }
                for direct in ryo_operators::prepare::service::relation_inputs(bound_plan, node_id)
                {
                    if absent_inputs.contains(&direct.input) {
                        let _prev = walk.input_relations.insert(direct.input, direct.relation);
                    }
                }
                for source in ryo_operators::prepare::service::sources(bound_plan, node_id) {
                    if let BoundSource::Node(prior) = source {
                        pending.push(*prior);
                    }
                }
            }
        }
    }

    /// Runs owner-side call preparation across all `inputs.targets`, partitioned by load.
    #[cfg(test)]
    #[must_use = "Lend the returned FrozenScan to every worker opened for this call."]
    pub(crate) fn share<'p, H>(&self, inputs: ScanInputs<'p, H>) -> FrozenScan<'p, H> {
        let share_start = self.instruments.enter(ScanPoint::Share.into());
        let snapshot = self.catalog.capture();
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
                if let Some(PreparedGroupWithHosts { group, .. }) =
                    self.prepare_group(key, &places, &inputs, &snapshot, None)
                {
                    total_bindings += usize::from(group.requirement_bindings);
                    total_programs += usize::from(group.requirement_programs);
                    total_bound_proofs += usize::from(group.screens.certified_roots());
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

        self.instruments.leave(share_start, &[]);
        FrozenScan {
            bindings: inputs.bindings,
            languages: inputs.languages,
            paths: inputs.paths,
            hosted: inputs.hosted,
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

    /// Materializes every target-referenced host table once per load so all sibling language
    /// groups share one frozen host dictionary and one packed host table set.
    fn build_shared_hosts_by_load<H>(
        &self,
        inputs: &ScanInputs<'_, H>,
        share_store: &mut Option<St::Store>,
        filled_sources: &mut FxHashSet<HostSource>,
    ) -> BTreeMap<Count, LoadSharedHosts<<St::Store as PackTables>::Packed>>
    where
        H: HostTables,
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
            let store =
                share_store.get_or_insert_with(|| self.stores.worker(WorkerShare(Count::from(1))));
            let mut load_dict =
                ryo_symbols::intern::service::seeded(ryo_programs::symbols(load.programs));
            let packed = fill_shared_host_tables(&sources, inputs.hosted, store, &mut load_dict);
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
            let frozen_host_dict = ryo_symbols::intern::service::freeze(load_dict);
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

    /// Runs owner-side call preparation and materializes immutable shared host tables once per
    /// load (not per language group) so every language group and worker shares one packed table
    /// and frozen host dictionary via `Arc`.
    #[must_use = "Lend the returned SharedScan to every worker opened for this call."]
    pub(crate) fn share_with_hosts<'p, H>(
        &self,
        inputs: ScanInputs<'p, H>,
    ) -> SharedScan<'p, H, <St::Store as PackTables>::Packed>
    where
        H: HostTables,
    {
        let share_start = self.instruments.enter(ScanPoint::Share.into());
        let snapshot = self.catalog.capture();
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
                let prepared =
                    self.prepare_group(key, &places, &inputs, &snapshot, shared_by_load.get(&load));
                if let Some(PreparedGroupWithHosts {
                    group,
                    hosts: shared_hosts,
                }) = prepared
                {
                    total_bindings += usize::from(group.requirement_bindings);
                    total_programs += usize::from(group.requirement_programs);
                    total_bound_proofs += usize::from(group.screens.certified_roots());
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
            inputs.hosted,
            &filled_sources,
            &mut share_store,
        );
        drop(share_store);

        self.instruments.leave(share_start, &[]);
        SharedScan {
            frozen: FrozenScan {
                bindings: inputs.bindings,
                languages: inputs.languages,
                paths: inputs.paths,
                hosted: inputs.hosted,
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

    /// Builds a shared [`ReservedWords`] map from an absent word sentinel, reserved
    /// unknown-reason IDs, and `&self.terms`, interning any missing declared terms into `dict`.
    fn build_reserved_words_from_parts(
        &self,
        absent: AbsentWord,
        reserved_ids: &[ryo_symbols::TextId],
        dict: &mut ryo_symbols::Dictionary,
    ) -> ReservedWords {
        let absent_cell = match absent {
            AbsentWord::Known(id) => CellWord::from(u64::from(u32::from(id))),
            AbsentWord::Missing => CellWord::from(0_u64),
        };
        let mut reserved = ryo_table::table::service::reserved_words(absent_cell);
        ryo_table::table::service::reserve(
            &mut reserved,
            CellWord::from(u64::from(u32::from(ryo_relations::NO_SYMBOL))),
            absent_cell,
        );
        for declared in self.terms.declared_terms() {
            let run_id = dict.intern(TextBytes::from(<&str>::from(declared.text).as_bytes()));
            ryo_table::table::service::reserve(
                &mut reserved,
                CellWord::from(u64::from(u32::from(declared.symbol))),
                CellWord::from(u64::from(u32::from(run_id))),
            );
        }
        for (idx, &run_id) in reserved_ids.iter().enumerate() {
            let reason = ryo_relations::UnknownReason::from(u8::try_from(idx).unwrap_or(u8::MAX));
            let sym = self.terms.unknown_symbol(reason);
            ryo_table::table::service::reserve(
                &mut reserved,
                CellWord::from(u64::from(u32::from(sym))),
                CellWord::from(u64::from(u32::from(run_id))),
            );
        }
        reserved
    }

    /// Opens a worker's [`ScanScratchCore`]: clones the locator, seeds group dictionaries and buffers,
    /// and fills only the [`HostSource`] tables referenced by `rules`.
    #[cfg(test)]
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    pub(crate) fn open_core<'s, 'p, H>(
        &self,
        shared: &'s FrozenScan<'p, H>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, L, H>
    where
        'p: 's,
        H: HostTables,
    {
        let seed_start = self.instruments.enter(ScanPoint::OpenSeeded.into());
        let rel_count = Count::from(shared.state().catalog.all.len());
        let mut seeded_groups = Vec::with_capacity(shared.state().groups.len());
        for (&key, group) in &shared.state().groups {
            let buffers = ryo_operators::run::service::open(&self.stores, share);
            seeded_groups.push(SeededGroup {
                key,
                buffers,
                reserved: group.reserved.clone(),
            });
        }
        self.instruments.leave(seed_start, &[]);

        let host_start = self.instruments.enter(ScanPoint::OpenHostTables.into());
        let mut host_buffers = ryo_operators::run::service::open(&self.stores, share);
        let opened_hosts =
            open_worker_host_tables(shared, rules, rel_count, seeded_groups, &mut host_buffers);
        self.instruments.leave(host_start, &[]);

        let tree_start = self.instruments.enter(ScanPoint::OpenTree.into());
        let reader_store = self.stores.worker(share);
        let empty_tree = FileTree::default();
        let visit_tree = FileTree::default();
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
            pending_language: Cell::new(None),
            lazy_opener: None,
            empty_tree,
            visit_tree,
            visit_symbols: ryo_language::Symbols::default(),
            file_field_words: WordSlice::default(),
            position_words: Vec::new(),
            last_distinct_pairs: Count::from(0_usize),
            last_literal_positions: Count::from(0_usize),
            open_counters: shared.state().open_counters,
        }
    }

    /// Opens a worker's [`ScanScratchCore`] lazily: defers per-language [`GroupWorkerState`]
    /// allocation and zero-copy shared host-table attachment until the first file of each language
    /// that this worker actually visits.
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    pub(crate) fn open_core_with_hosts<'s, 'p, H>(
        &'s self,
        shared: &'s SharedScan<'p, H, <St::Store as PackTables>::Packed>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, L, H>
    where
        'p: 's,
        H: HostTables,
    {
        let frozen = &shared.frozen;
        let seed_start = self.instruments.enter(ScanPoint::OpenSeeded.into());
        let rel_count = Count::from(frozen.state().catalog.all.len());
        self.instruments.leave(seed_start, &[]);

        let host_start = self.instruments.enter(ScanPoint::OpenHostTables.into());
        let host_buffers = ryo_operators::run::service::open(&self.stores, share);
        let JobHostMetadata {
            host_sources_by_load,
            host_refusals,
        } = collect_job_host_metadata(frozen, &shared.host_tables, rules);
        self.instruments.leave(host_start, &[]);

        let tree_start = self.instruments.enter(ScanPoint::OpenTree.into());
        let reader_store = self.stores.worker(share);
        let empty_tree = FileTree::default();
        let visit_tree = FileTree::default();
        self.instruments.leave(tree_start, &[]);

        let group_count = frozen.state().groups.len();
        let mut spare_buffers = Vec::with_capacity(group_count);
        for _ in 0_usize..group_count {
            spare_buffers.push(ryo_operators::run::service::open(&self.stores, share));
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
            pending_language: Cell::new(None),
            lazy_opener: Some(lazy_opener),
            empty_tree,
            visit_tree,
            visit_symbols: ryo_language::Symbols::default(),
            file_field_words: WordSlice::default(),
            position_words: Vec::new(),
            last_distinct_pairs: Count::from(0_usize),
            last_literal_positions: Count::from(0_usize),
            open_counters: frozen.state().open_counters,
        }
    }

    /// Materializes host sources referenced only by ungrouped bindings once to capture any refusals.
    fn collect_ungrouped_host_refusals<H>(
        &self,
        bindings: &[ScanBinding],
        hosted: &[H],
        filled_sources: &FxHashSet<HostSource>,
        share_store: &mut Option<St::Store>,
    ) -> BTreeMap<HostSource, FileRefusal>
    where
        H: HostTables,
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
            let store =
                share_store.get_or_insert_with(|| self.stores.worker(WorkerShare(Count::from(1))));
            let mut scratch_dict =
                ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
            let extra =
                fill_shared_host_tables(&ungrouped_sources, hosted, store, &mut scratch_dict);
            for (src, res) in extra {
                if let Err(err) = res {
                    let _entry = ungrouped_refusals.entry(src).or_insert(err);
                }
            }
        }
        ungrouped_refusals
    }
}

/// Seeded per-group buffers and unfrozen dictionary assembled before filling group host tables.
#[cfg(test)]
struct SeededGroup<S>
where
    S: Tables,
{
    /// Target group key.
    key: GroupKey,
    /// Opened operator buffers for this group.
    buffers: ryo_operators::FileBuffers<S>,
    /// Shared reserved symbol translations built against `group.dictionary`.
    reserved: ReservedWords,
}

/// Completed per-group worker states and aligned host tables returned by [`open_worker_host_tables`].
#[cfg(test)]
struct OpenedWorkerHosts<S>
where
    S: Tables,
{
    /// Finalized per-group worker states with host text cells frozen in each group's base dictionary.
    groups: BTreeMap<GroupKey, GroupWorkerState<S>>,
    /// Per-source refusal entries for demand-time refusal resolution.
    host_refusals: BTreeMap<HostSource, FileRefusal>,
    /// Owned per-group host tables (single owner) released back to `host_buffers` on worker close.
    group_host_tables: BTreeMap<GroupKey, BTreeMap<HostSource, Result<S::Table, FileRefusal>>>,
}

/// Fills job-referenced host tables into each prepared group's base dictionary before freezing it,
/// guaranteeing exact `TextId` alignment across all files scanned by this worker.
#[cfg(test)]
fn open_worker_host_tables<S, H>(
    shared: &FrozenScan<'_, H>,
    rules: JobRules<'_>,
    rel_count: Count,
    seeded_groups: Vec<SeededGroup<S>>,
    host_buffers: &mut ryo_operators::FileBuffers<S>,
) -> OpenedWorkerHosts<S>
where
    S: Tables,
    H: HostTables,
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
    let mut groups: BTreeMap<GroupKey, GroupWorkerState<S>> = BTreeMap::new();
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
        let dictionary = if group_sources.is_empty() {
            group_dict.map_or_else(
                || ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default()),
                ryo_symbols::intern::service::layer,
            )
        } else {
            let mut base_dict = group_dict.map_or_else(
                || ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default()),
                ryo_symbols::intern::service::seeded,
            );
            let tables = fill_job_host_tables(
                group_sources,
                shared.state().hosted,
                host_buffers,
                &mut base_dict,
            );
            for (&src, res) in &tables {
                let _inserted = filled_sources.insert(src);
                if let Err(err) = res {
                    let _entry = host_refusals.entry(src).or_insert_with(|| err.clone());
                }
            }
            let _old_tables = group_host_tables.insert(key, tables);
            let base_frozen = ryo_symbols::intern::service::freeze(base_dict);
            ryo_symbols::intern::service::layer(&base_frozen)
        };
        let _old = groups.insert(
            key,
            GroupWorkerState {
                buffers,
                dictionary,
                fact_cache: FileFactCache::new(rel_count),
                file_word_cache: WordTranslationCache::default(),
                named_word_cache: WordTranslationCache::default(),
                reserved,
                answer_words: AnswerWords::new(),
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
        let mut scratch_dict =
            ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
        let extra = fill_job_host_tables(
            &ungrouped_sources,
            shared.state().hosted,
            host_buffers,
            &mut scratch_dict,
        );
        for (src, res) in extra {
            match res {
                Ok(table) => ryo_operators::run::service::release(host_buffers, table),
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

/// Mutable accumulator passed while folding runnable binding demands for one file selection.
struct DemandAccumulator {
    /// Named schemas declared by the active language, keyed by relation name.
    named_by_name: BTreeMap<AnswerText, &'static FileRelation>,
    /// Named schemas declared only by other registered languages, keyed by relation name.
    absent_by_name: BTreeMap<AnswerText, &'static FileRelation>,
    /// Output per-file demand under construction.
    demand: FileDemand,
}

/// Accumulates one runnable binding's relation, named, and tree demands into `accum`.
fn accumulate_binding_demand<H>(
    shared: &FrozenScan<'_, H>,
    group: &PreparedGroup,
    binding_num: BindingNumber,
    lang_decls: &'static [FileRelation],
    accum: &mut DemandAccumulator,
) -> Result<(), BindingRefusal> {
    let reads = ryo_programs::reads(&group.bound, binding_num)
        .map_err(|err| BindingRefusal::from(err.to_string()))?;
    accum.demand.has_plan = Presence::Present;
    if matches!(
        ryo_programs::bound_cut(&group.bound, binding_num),
        RuleCut::Split(_)
    ) {
        accum.demand.has_cut = Presence::Present;
    }
    for decl_name in &reads.declared {
        if let Some(schema) = lang_decls
            .iter()
            .find(|candidate| <&str>::from(candidate.name) == decl_name.as_ref())
        {
            let key = AnswerText::from(<&str>::from(schema.name).to_owned());
            let _old = accum.named_by_name.insert(key, schema);
            accum.demand.needs_native = Presence::Present;
        } else if let Some(schema) = shared
            .state()
            .languages
            .iter()
            .flat_map(|lang| lang.connection.walk().named_declarations())
            .find(|candidate| <&str>::from(candidate.name) == decl_name.as_ref())
        {
            let key = AnswerText::from(<&str>::from(schema.name).to_owned());
            let _old = accum.absent_by_name.insert(key, schema);
        } else {
            // Declared relation is unknown to all registered languages; nothing to materialize.
        }
    }
    for &need in &reads.tree {
        match need {
            TreeNeed::Fields => accum.demand.needs_fields = Presence::Present,
            TreeNeed::Render => accum.demand.needs_native = Presence::Present,
            TreeNeed::Words => {}
        }
    }
    let gate_tree = ryo_programs::gate_reads(&group.bound, binding_num)
        .map_or(reads.tree.as_ref(), |gate| gate.gate_tree);
    for &need in gate_tree
        .iter()
        .chain(group.screens.tree_needs(binding_num).iter())
    {
        match need {
            TreeNeed::Fields => accum.demand.needs_fields = Presence::Present,
            TreeNeed::Words => accum.demand.needs_words = Presence::Present,
            TreeNeed::Render => accum.demand.needs_native = Presence::Present,
        }
    }
    Ok(())
}

/// Resolved prepared group and dense binding ordinal for demand accumulation.
struct ResolvedBinding<'s> {
    /// Owning prepared group.
    group: &'s PreparedGroup,
    /// Dense per-group binding ordinal.
    binding: BindingNumber,
}

/// Resolves one enabled binding into its [`ResolvedBinding`] or a [`FileRefusal`].
fn resolve_binding_for_demand<'s, H>(
    shared: &'s FrozenScan<'s, H>,
    host_refusals: &BTreeMap<HostSource, FileRefusal>,
    language: FileLanguage,
    binding: BindingPlace,
) -> Result<ResolvedBinding<'s>, FileRefusal> {
    let binding_spec = shared
        .state()
        .bindings
        .get(usize::from(binding.0))
        .ok_or_else(|| {
            FileRefusal::Unbound(BindingRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned()))
        })?;
    if let Some(refusal) = binding_spec
        .hosted
        .iter()
        .find_map(|src| host_refusals.get(src).cloned())
    {
        return Err(refusal);
    }
    let group_key = GroupKey {
        load: binding_spec.load,
        language,
    };
    let group = shared.state().groups.get(&group_key).ok_or_else(|| {
        FileRefusal::Unbound(BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))
    })?;
    if let Some(refusal) = group.refusals.get(&binding) {
        return Err(FileRefusal::Unbound(refusal.clone()));
    }
    let &binding_num = group.place_to_binding.get(&binding).ok_or_else(|| {
        FileRefusal::Unbound(BindingRefusal::from(MSG_BINDING_MISSING.to_owned()))
    })?;
    Ok(ResolvedBinding {
        group,
        binding: binding_num,
    })
}

/// Computes the per-file [`FileDemand`] for one selection of enabled bindings against `shared`.
#[must_use = "Inspect FileDemand to determine whether to lend the file and what relations to request."]
pub(crate) fn compute_file_demand<H>(
    shared: &FrozenScan<'_, H>,
    host_refusals: &BTreeMap<HostSource, FileRefusal>,
    language: FileLanguage,
    rules: EnabledRules<'_>,
) -> FileDemand {
    let mut accum = DemandAccumulator {
        named_by_name: BTreeMap::new(),
        absent_by_name: BTreeMap::new(),
        demand: FileDemand::default(),
    };
    let lang_decls: &'static [FileRelation] = match language {
        FileLanguage::Claimed(lang_num) => shared
            .state()
            .languages
            .get(usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX))
            .map_or(&[], |lang| lang.connection.walk().named_declarations()),
        FileLanguage::Unclaimed => &[],
    };

    for (rule_idx, enabled) in rules.rules.iter().enumerate() {
        let is_cut = if shared.state().cut_bindings.contains(&enabled.binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let resolved = resolve_binding_for_demand(shared, host_refusals, language, enabled.binding)
            .and_then(|found| {
                accumulate_binding_demand(
                    shared,
                    found.group,
                    found.binding,
                    lang_decls,
                    &mut accum,
                )
                .map_err(FileRefusal::Unbound)
            });
        if let Err(refusal) = resolved {
            accum.demand.initial_refusals.push(InitialRefusal {
                rule_index: Count::from(rule_idx),
                binding: enabled.binding,
                is_cut,
                refusal,
            });
        }
    }
    accum.demand.named = accum.named_by_name.into_values().collect();
    accum.demand.absent_named = accum.absent_by_name.into_values().collect();
    accum.demand
}

/// Recursively collects step ordinals referenced by a [`NodeDemand`] tree.
fn collect_demand_nodes(
    bound: &ryo_programs::BoundPrograms,
    binding: BindingNumber,
    demand: &NodeDemand,
    out: &mut Vec<PlanNodeId>,
) {
    match demand {
        NodeDemand::Column { step, .. } => {
            out.push(ryo_programs::node(bound, binding, *step));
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
/// and deterministic linear-scan [`ryo_operators::SlotColoring`] for every per-file plan node in
/// `bound`.
fn build_release_schedule(
    bound: &ryo_programs::BoundPrograms,
    binding_count: Count,
) -> ReleaseSchedule {
    let count = usize::from(binding_count);
    let plan = ryo_programs::bound_plan(bound);
    let total_nodes = usize::from(ryo_operators::prepare::service::node_count(plan));
    if count <= 1_usize || total_nodes == 0_usize {
        return ReleaseSchedule::default();
    }

    let mut first_turn: Vec<Option<super::types::ReleaseTurn>> = vec![None; total_nodes];
    let mut last_turn: Vec<Option<super::types::ReleaseTurn>> = vec![None; total_nodes];
    let mut visited_turn: Vec<usize> = vec![usize::MAX; total_nodes];
    let mut stack: Vec<PlanNodeId> = Vec::new();

    for turn in 0..count {
        let binding_num = BindingNumber(Count::from(turn));
        if ryo_programs::reads(bound, binding_num).is_err() {
            continue;
        }
        stack.clear();
        match ryo_programs::bound_cut(bound, binding_num) {
            RuleCut::FileLocal => {
                stack.push(ryo_programs::bound_emit(bound, binding_num).node);
            }
            RuleCut::Split(cut) => {
                for crossing in &cut.crossing {
                    stack.push(ryo_programs::node(bound, binding_num, crossing.step));
                    match &crossing.bound {
                        CrossingBound::All => {}
                        CrossingBound::BelowAncestorDomain(step) => {
                            stack.push(ryo_programs::node(bound, binding_num, *step));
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
                *slot = Some(super::types::ReleaseTurn(turn));
            }
            if let Some(slot) = last_turn.get_mut(idx) {
                *slot = Some(super::types::ReleaseTurn(turn));
            }
            for &src in ryo_operators::prepare::service::inputs(plan, nid) {
                stack.push(src);
            }
            for src in ryo_operators::prepare::service::sources(plan, nid) {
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
/// [`ryo_operators::FrameSlot`]s to per-file plan nodes with disjoint `[first_turn..=last_turn]`
/// intervals.
fn compute_slot_coloring(
    plan: &ryo_operators::PreparedProgram,
    first_turn: &[Option<super::types::ReleaseTurn>],
    last_turn: &[Option<super::types::ReleaseTurn>],
) -> ryo_operators::FrameColoring {
    use core::cmp::Reverse;
    use std::collections::BinaryHeap;

    let total_nodes = last_turn.len();
    let mut intervals: Vec<(usize, usize, usize)> = Vec::new();
    for idx in 0..total_nodes {
        if let (Some(Some(first)), Some(Some(last))) = (first_turn.get(idx), last_turn.get(idx))
            && let Ok(raw) = u32::try_from(idx)
            && ryo_operators::prepare::service::scope(plan, PlanNodeId::from(raw))
                == StepScope::PerFile
        {
            intervals.push((first.0, last.0, idx));
        }
    }
    if intervals.is_empty() {
        return ryo_operators::FrameColoring::Identity;
    }
    intervals.sort_unstable();

    let mut node_to_slot = vec![ryo_operators::FrameSlot(u32::MAX); total_nodes];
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
            *slot = ryo_operators::FrameSlot(assigned);
        }
        active.push(Reverse((last, assigned)));
    }

    let slot_count = Count::from(usize::try_from(next_slot).unwrap_or(total_nodes));
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ u64::from(next_slot);
    for slot in &node_to_slot {
        hash ^= u64::from(slot.0);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    ryo_operators::FrameColoring::Colored(Arc::new(ryo_operators::SlotColoring {
        fingerprint: ryo_operators::ColoringFingerprint(hash),
        node_to_slot: node_to_slot.into_boxed_slice(),
        slot_count,
    }))
}

/// Packs per-node final consumer turns into a compact CSR [`ReleaseSchedule`].
fn pack_release_schedule(
    plan: &ryo_operators::PreparedProgram,
    last_turn: &[Option<super::types::ReleaseTurn>],
    binding_count: Count,
    coloring: ryo_operators::FrameColoring,
) -> ReleaseSchedule {
    let count = usize::from(binding_count);
    let mut counts = vec![0_usize; count];
    let mut scheduled_total = 0_usize;
    for (idx, &maybe_turn) in last_turn.iter().enumerate() {
        if let Some(super::types::ReleaseTurn(turn)) = maybe_turn
            && turn + 1_usize < count
            && let Ok(raw) = u32::try_from(idx)
            && ryo_operators::prepare::service::scope(plan, PlanNodeId::from(raw))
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
    offsets.push(super::types::ReleaseOffset(0_usize));
    for bucket in &counts {
        acc += *bucket;
        offsets.push(super::types::ReleaseOffset(acc));
    }
    let mut cursor: Vec<usize> = offsets
        .get(..count)
        .unwrap_or_default()
        .iter()
        .map(|offset| offset.0)
        .collect();
    let mut nodes = vec![PlanNodeId::from(0_u32); scheduled_total];
    for (idx, &maybe_turn) in last_turn.iter().enumerate() {
        if let Some(super::types::ReleaseTurn(turn)) = maybe_turn
            && turn + 1_usize < count
            && let Ok(raw) = u32::try_from(idx)
        {
            let nid = PlanNodeId::from(raw);
            if ryo_operators::prepare::service::scope(plan, nid) == StepScope::PerFile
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

/// Resolves per-file demand, interning by `(language, selection)` and borrowing directly without
/// cloning on cache hit, and records `language` so lazy per-language worker groups open before scan.
#[must_use = "Use the borrowed FileDemand to drive the file visit."]
pub(crate) fn resolve_file_demand<'a, S, L, H>(
    common_demands: &'a mut FxHashMap<SelectionKey, FileDemand>,
    core: &ScanScratchCore<'_, S, L, H>,
    language: FileLanguage,
    rules: EnabledRules<'_>,
) -> &'a FileDemand
where
    S: Tables,
{
    core.pending_language.set(Some(language));
    let key = SelectionKey {
        language,
        selection: rules.selection,
    };
    common_demands
        .entry(key)
        .or_insert_with(|| compute_file_demand(core.shared, &core.host_refusals, language, rules))
}
