//! Concrete `CrossFileService<E>` implementation and its `CrossFileEnv` collaborator environment.

use super::concepts::budget::interface::RuleBudget;
use super::concepts::carry::service::CarryService;
use super::concepts::carry::types::Handover;
use super::concepts::evaluate::service::EvaluateService;
use super::concepts::framing::service::FramingService;
use super::concepts::framing::types::{RequestIndex, ShardData};
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::last_reader::service::LastReaderService;
use super::concepts::missing::interface::MissingContribution;
use super::concepts::population::interface::{BuildPopulation, PopulationFactory};
use super::concepts::population::service::PopulationParts;
use super::concepts::population::types::{
    ClosedPopulations, CollectedPopulation, CollectedRequests, InventoryInputsDigest,
    ProjectPopulation, ProjectPopulationSlot,
};
use super::concepts::project_collect::service::{
    ProjectCollectService, check_observation_freshness,
};
use super::concepts::project_collect::types::{
    ClosedCollectRequest, DigestState, ObservationFreshness,
};
use super::concepts::source_read::interface::CrossFileSource;
use super::concepts::spread::interface::CrossFileSpread;
use super::concepts::spread::types::CrossFileJobs;
use super::errors::CrossFileError;
use super::interface::CrossFile;
use super::types::{
    CrossFileAnswers, CrossFileCount, CrossFilePoint, CrossFileRun, Handovers, ProjectAuthority,
    ProjectInputs, RequestDependencies, RequestUnread,
};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::RuleAnswer;
use core::fmt;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{FileProject, LanguagePort, SymbolTable};
use ryo_operators::{OperatorCatalog, RuleOrdinal, Run};
use ryo_programs::Programs;
use ryo_relations::{catalog::interface::Catalog, description::interface::Description};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::{table::types::Count, pack_tables::interface::PackTablesServicePort as PackTables, tables::{interface::TablesServicePort as StoreFactory, types::WorkerShare}, stored_read::interface::StoredReadServicePort as StoredRead, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::locate::interface::LocateServicePort as Locate;
use std::sync::Arc;

/// Collaborator environment injected into [`CrossFileService`].
pub trait CrossFileEnv: Send + Sync {
    /// Creates the per-file project population builder from shared collaborators.
    type Populations: PopulationFactory<
            PopulationPartsFor<Self>,
            Builder: BuildPopulation<
                Instruments = Self::Instruments,
                Population = PopulationFor<Self>,
            > + Send
                         + Sync,
        >;
    /// Static linked-language port used for pre-file and closed project reads.
    type Language: LanguagePort<Instruments = Self::Instruments>;
    /// Creates the dictionaries used by workers and the coordinator.
    type Dictionaries: ryo_symbols::intern::interface::InternServicePort<Instruments = Self::Instruments>;
    /// Creates the empty semantic tree required by cross-file evaluation.
    type Trees: ryo_tree::trees::interface::TreesServicePort<Instruments = Self::Instruments>;
    /// Table store factory creating one worker store per shard.
    type Stores: StoreFactory + Send + Sync;
    /// Host table supplier fixed by the composing edge.
    type Host: HostTables;
    /// Static catalog metadata.
    type Catalog: Catalog + Send + Sync;
    /// Static relation description metadata (`needs_notes`).
    type Description: Description + Send + Sync;
    /// Static operator catalog metadata.
    type Operators: OperatorCatalog + Send + Sync;
    /// Language symbol table reader for decoding language symbols during project reads.
    type Symbols: SymbolTable + Send + Sync;
    /// Selected projector for live typed project batches.
    type Projector: ryo_relations::form::interface::ProjectRows + Send + Sync + Clone;
    /// Operator graph evaluator.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Template line/column locator cloned per file on each shard.
    type Locate: Locate + Clone + Send + Sync;
    /// Shard spreading policy (`SerialSpread` or a scheduler-backed implementation).
    type Spread: CrossFileSpread<<Self::Stores as StoreFactory>::Store>;
    /// Per-rule budget guard (`UnboundedBudget` or resident-memory guard).
    type Budget: RuleBudget;
    /// Late open error lookup for inventory slots missing a contribution.
    type Missing: MissingContribution;
    /// Measuring adapter for `cross_file.*` points and outcomes.
    type Instruments: Instruments + Clone;
}

/// Collaborators injected into [`CrossFileService::new`].
pub struct CrossFileParts<E>
where
    E: CrossFileEnv,
{
    /// Static linked-language port used for pre-file and closed project reads.
    pub language: E::Language,
    /// Factory selected by the edge for per-file project population.
    pub populations: E::Populations,
    /// Worker dictionary factory.
    pub dictionaries: E::Dictionaries,
    /// Worker file tree factory.
    pub trees: E::Trees,
    /// Table store factory creating one worker store per shard.
    pub stores: E::Stores,
    /// Static catalog metadata.
    pub catalog: E::Catalog,
    /// Static relation description metadata (`needs_notes`).
    pub description: E::Description,
    /// Static operator catalog metadata.
    pub operators: E::Operators,
    /// Language symbol table reader for project symbol decoding.
    pub symbols: E::Symbols,
    /// Typed projector and its worker-bound report delivery.
    pub projector: E::Projector,
    /// Operator graph evaluator.
    pub run: E::Run,
    /// Template line/column locator cloned per file on each shard.
    pub locate: E::Locate,
    /// Shard spreading policy.
    pub spread: E::Spread,
    /// Per-rule budget guard.
    pub budget: E::Budget,
    /// Late open error lookup for inventory slots missing a contribution.
    pub missing: E::Missing,
    /// Measuring adapter for `cross_file.*` points and outcomes.
    pub instruments: E::Instruments,
}

impl<E> fmt::Debug for CrossFileParts<E>
where
    E: CrossFileEnv,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CrossFileParts))
            .finish_non_exhaustive()
    }
}

/// Per-file tables returned by this environment's builder.
type PopulationFor<E> = ProjectPopulation<
    <<<E as CrossFileEnv>::Stores as StoreFactory>::Store as PackTables>::Packed,
    <E as CrossFileEnv>::Instruments,
    <E as CrossFileEnv>::Symbols,
    <E as CrossFileEnv>::Projector,
    <E as CrossFileEnv>::Dictionaries,
>;

/// Shared project population inputs for this environment.
type PopulationPartsFor<E> = PopulationParts<
    <E as CrossFileEnv>::Language,
    <E as CrossFileEnv>::Stores,
    <E as CrossFileEnv>::Catalog,
    <E as CrossFileEnv>::Description,
    <E as CrossFileEnv>::Symbols,
    <E as CrossFileEnv>::Instruments,
    <E as CrossFileEnv>::Projector,
    <E as CrossFileEnv>::Dictionaries,
>;

/// Environment-specialized closed project collection sub-service.
type EnvProjectCollectService<E> = ProjectCollectService<
    <E as CrossFileEnv>::Language,
    <E as CrossFileEnv>::Catalog,
    <E as CrossFileEnv>::Symbols,
    <E as CrossFileEnv>::Missing,
    <E as CrossFileEnv>::Instruments,
    <E as CrossFileEnv>::Dictionaries,
>;

/// Environment-specialized shard evaluation sub-service.
type EnvEvaluateService<E> = EvaluateService<
    <E as CrossFileEnv>::Stores,
    <E as CrossFileEnv>::Catalog,
    <E as CrossFileEnv>::Operators,
    <E as CrossFileEnv>::Run,
    <E as CrossFileEnv>::Locate,
    <E as CrossFileEnv>::Budget,
    <E as CrossFileEnv>::Instruments,
    <E as CrossFileEnv>::Trees,
    <E as CrossFileEnv>::Dictionaries,
>;

/// Concrete [`CrossFile`] service owning its constructed sub-services and collaborators.
pub struct CrossFileService<E>
where
    E: CrossFileEnv,
{
    /// Shared worker store factory.
    stores: Arc<E::Stores>,
    /// Handover suffix finalization and coordinator join sub-service.
    carry: CarryService<E::Instruments, E::Dictionaries>,
    /// Opens worker handovers and replaces the shared coordinator dictionary.
    dictionaries: E::Dictionaries,
    /// Pre-scan per-file project population sub-service.
    population: <E::Populations as PopulationFactory<PopulationPartsFor<E>>>::Builder,
    /// Closed project population collection and caching sub-service.
    project_collect: EnvProjectCollectService<E>,
    /// Work-group planning and framing sub-service.
    framing: FramingService<E::Catalog, E::Operators, E::Instruments, E::Dictionaries>,
    /// Interleaved shard evaluation sub-service.
    evaluate: EnvEvaluateService<E>,
    /// Last-reader release sub-service.
    last_reader: LastReaderService<E::Instruments>,
    /// Shard spread policy.
    spread: E::Spread,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E> fmt::Debug for CrossFileService<E>
where
    E: CrossFileEnv,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CrossFileService))
            .finish_non_exhaustive()
    }
}

/// Whether two [`ProjectAuthority`] values denote the same repository authority.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthorityMatch {
    /// Both requests read the same authority.
    Same,
    /// Requests target distinct authorities.
    Different,
}

/// Whether two requests share identical closed-project collection inputs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InputMatch {
    /// Collection inputs match exactly and can share one closed collection pass.
    Same,
    /// Collection inputs differ and must be collected separately.
    Different,
}

/// Compares two [`ProjectAuthority`] values by value.
fn same_project_authority(
    left: ProjectAuthority<'_>,
    right: ProjectAuthority<'_>,
) -> AuthorityMatch {
    match (left, right) {
        (ProjectAuthority::Given, ProjectAuthority::Given) => AuthorityMatch::Same,
        (ProjectAuthority::Disk(left_path), ProjectAuthority::Disk(right_path)) => {
            if left_path == right_path {
                AuthorityMatch::Same
            } else {
                AuthorityMatch::Different
            }
        }
        (ProjectAuthority::Given, ProjectAuthority::Disk(_))
        | (ProjectAuthority::Disk(_), ProjectAuthority::Given) => AuthorityMatch::Different,
    }
}

/// Reports whether two requests share identical closed-project collection inputs.
fn same_collection_inputs<O>(
    left: &ProjectInputs<'_, O>,
    left_digest: InventoryInputsDigest,
    right: &ProjectInputs<'_, O>,
    right_digest: InventoryInputsDigest,
) -> InputMatch {
    if left_digest == right_digest
        && left.root == right.root
        && same_project_authority(left.authority, right.authority) == AuthorityMatch::Same
        && left.root_check == right.root_check
        && left.scope == right.scope
        && left.given_inventory == right.given_inventory
        && left.inventory == right.inventory
    {
        InputMatch::Same
    } else {
        InputMatch::Different
    }
}

/// Group of requests sharing identical closed-project collection inputs whose wanted relations
/// can be coalesced into one closed collection pass.
struct CoalescedCollectionGroup {
    /// Representative request index supplying the shared [`ProjectInputs`] and `inventory_files`.
    representative: RequestIndex,
    /// Content digest of the representative request's inventory inputs.
    inputs_digest: InventoryInputsDigest,
    /// Indices into `run.requests` belonging to this group.
    members: Vec<RequestIndex>,
    /// Sorted deduplicated union of wanted project relations across [`Self::members`].
    union_wanted: Vec<ryo_relations::catalog::types::Relation>,
}

/// Mutable accumulators populated while resolving coalesced closed-project populations.
struct CollectedRequestSlots<P>
where
    P: StoredRead + Send + Sync + 'static,
{
    /// Deduplicated active closed populations indexed by [`ProjectPopulationSlot::Active`].
    active_populations: Vec<Arc<CollectedPopulation<P>>>,
    /// Per-request population slot assignments.
    pop_slots: Vec<ProjectPopulationSlot>,
    /// Per-request consulted/observed dependency metadata in original request order.
    dependencies_by_req: Vec<Option<RequestDependencies>>,
    /// Per-request unread file lists in original request order.
    unread_by_req: Vec<Option<RequestUnread>>,
}

impl<P> CollectedRequestSlots<P>
where
    P: StoredRead + Send + Sync + 'static,
{
    /// Allocates empty per-request slots sized for `req_count`.
    fn empty(req_count: Count) -> Self {
        let len = usize::from(req_count);
        Self {
            active_populations: Vec::new(),
            pop_slots: vec![ProjectPopulationSlot::None; len],
            dependencies_by_req: vec![None; len],
            unread_by_req: vec![None; len],
        }
    }

    /// Records one collected population into `pop_slots`, `dependencies_by_req`, and `unread_by_req`.
    fn record_member(
        &mut self,
        req_idx: RequestIndex,
        req_place: crate::scan::types::RequestPlace,
        slot: Count,
        pop: &CollectedPopulation<P>,
    ) {
        if let Some(target) = self.pop_slots.get_mut(req_idx.0) {
            *target = ProjectPopulationSlot::Active(slot);
        }
        if let Some(dep_slot) = self.dependencies_by_req.get_mut(req_idx.0) {
            *dep_slot = Some(RequestDependencies {
                request: req_place,
                consulted: pop.consulted.clone(),
                observed: pop.observed.clone(),
            });
        }
        if !pop.refused.is_empty()
            && let Some(unread_slot) = self.unread_by_req.get_mut(req_idx.0)
        {
            *unread_slot = Some(RequestUnread {
                request: req_place,
                files: pop.refused.clone().into_boxed_slice(),
            });
        }
    }
}

/// Mutable coordinator context passed when resolving coalesced closed-project population groups.
struct PopulationCollectContext<'a, S, H, O>
where
    S: Tables,
{
    /// Active cross-file run holding requests.
    run: &'a CrossFileRun<'a, H, O>,
    /// Per-request sorted wanted relation lists.
    per_req_wanted: &'a [Vec<ryo_relations::catalog::types::Relation>],
    /// Coordinator store used for packing newly collected project relations.
    coord_store: &'a mut S,
    /// Coordinator-joined handovers supplying per-file notes and manifests.
    joined: &'a JoinedHandovers<S>,
    /// Cross-run cache of retained closed project populations.
    retained: &'a mut ClosedPopulations<S::Packed>,
    /// Output accumulators for the active cross-file run.
    slots: CollectedRequestSlots<S::Packed>,
}

impl<E> CrossFileService<E>
where
    E: CrossFileEnv,
{
    /// Receives every cross-file collaborator at composition time through [`CrossFileParts`].
    #[must_use = "Constructing CrossFileService has no effect unless CrossFile methods are called."]
    pub fn new(parts: CrossFileParts<E>) -> Self {
        let language = Arc::new(parts.language);
        let stores = Arc::new(parts.stores);
        let catalog = Arc::new(parts.catalog);
        let operators = Arc::new(parts.operators);
        let symbols = Arc::new(parts.symbols);
        let carry = CarryService::new(parts.instruments.clone(), parts.dictionaries.clone());
        let population = parts.populations.create(PopulationParts {
            language: Arc::clone(&language),
            stores: Arc::clone(&stores),
            catalog: Arc::clone(&catalog),
            description: parts.description,
            symbols: Arc::clone(&symbols),
            projector: parts.projector,
            instruments: parts.instruments.clone(),
            dictionaries: parts.dictionaries.clone(),
        });
        let project_collect = ProjectCollectService::new(
            language,
            Arc::clone(&catalog),
            symbols,
            parts.missing,
            parts.instruments.clone(),
            parts.dictionaries.clone(),
        );
        let framing = FramingService::new(
            Arc::clone(&catalog),
            Arc::clone(&operators),
            parts.dictionaries.clone(),
            parts.instruments.clone(),
        );
        let evaluate = EvaluateService::new(
            crate::cross_file::concepts::evaluate::types::EvaluationSources {
                stores: Arc::clone(&stores),
                catalog,
                operators,
            },
            parts.run,
            parts.locate,
            parts.budget,
            parts.instruments.clone(),
            parts.dictionaries.clone(),
            parts.trees,
        );
        let last_reader = LastReaderService::new(parts.instruments.clone());
        Self {
            stores,
            carry,
            dictionaries: parts.dictionaries,
            population,
            project_collect,
            framing,
            evaluate,
            last_reader,
            spread: parts.spread,
            instruments: parts.instruments,
        }
    }

    /// Collects one coalesced request group using its union `wanted` set, falling back to exact
    /// per-member collection if distinct subsets hit a refusal or unread file.
    fn resolve_coalesced_group<O>(
        &self,
        mut group: CoalescedCollectionGroup,
        ctx: &mut PopulationCollectContext<'_, <E::Stores as StoreFactory>::Store, E::Host, O>,
    ) where
        O: FileProject,
    {
        group.union_wanted.sort_unstable();
        group.union_wanted.dedup();
        let Some(rep_req) = ctx.run.requests.get(group.representative.0) else {
            return;
        };
        let has_distinct_subsets = group.members.iter().any(|&idx| {
            ctx.per_req_wanted
                .get(idx.0)
                .is_some_and(|member_wanted| member_wanted != &group.union_wanted)
        });
        let union_will_refuse_files = has_distinct_subsets
            && rep_req.inventory_files.iter().any(|file| {
                matches!(
                    file,
                    crate::cross_file::types::RequestFile::Unread { .. }
                        | crate::cross_file::types::RequestFile::Absent { .. }
                )
            });
        let union_outcome = if union_will_refuse_files {
            None
        } else {
            let union_collect = ClosedCollectRequest {
                inputs: &rep_req.inputs,
                inventory_files: rep_req.inventory_files,
                joined: ctx.joined,
                wanted: &group.union_wanted,
            };
            Some(self.project_collect.ensure_closed_population(
                ctx.coord_store,
                &union_collect,
                ctx.retained,
            ))
        };
        match union_outcome {
            Some(Ok(pop))
                if (!has_distinct_subsets || pop.refused.is_empty())
                    && group.members.iter().all(|&member_idx| {
                        member_idx == group.representative
                            || ctx
                                .run
                                .requests
                                .get(member_idx.0)
                                .is_some_and(|member_req| {
                                    check_observation_freshness(
                                        member_req.inputs.observe,
                                        &pop.observed,
                                    ) == ObservationFreshness::Fresh
                                })
                    }) =>
            {
                let slot = Count::from(ctx.slots.active_populations.len());
                for &member_idx in &group.members {
                    if let Some(member_req) = ctx.run.requests.get(member_idx.0) {
                        ctx.slots
                            .record_member(member_idx, member_req.request, slot, pop.as_ref());
                    }
                }
                ctx.slots.active_populations.push(pop);
            }
            Some(Err(refusal)) if !has_distinct_subsets => {
                for &member_idx in &group.members {
                    if let Some(target) = ctx.slots.pop_slots.get_mut(member_idx.0) {
                        *target = ProjectPopulationSlot::Refused(refusal.clone());
                    }
                }
            }
            None | Some(Ok(_) | Err(_)) => {
                self.collect_group_members_individually(&group.members, ctx);
            }
        }
    }

    /// Collects each member request in `members` with its own exact `wanted` relation subset.
    fn collect_group_members_individually<O>(
        &self,
        members: &[RequestIndex],
        ctx: &mut PopulationCollectContext<'_, <E::Stores as StoreFactory>::Store, E::Host, O>,
    ) where
        O: FileProject,
    {
        for &member_idx in members {
            let (Some(member_req), Some(member_wanted)) = (
                ctx.run.requests.get(member_idx.0),
                ctx.per_req_wanted.get(member_idx.0),
            ) else {
                continue;
            };
            let collect_req = ClosedCollectRequest {
                inputs: &member_req.inputs,
                inventory_files: member_req.inventory_files,
                joined: ctx.joined,
                wanted: member_wanted,
            };
            match self.project_collect.ensure_closed_population(
                ctx.coord_store,
                &collect_req,
                ctx.retained,
            ) {
                Ok(pop) => {
                    let slot = Count::from(ctx.slots.active_populations.len());
                    ctx.slots
                        .record_member(member_idx, member_req.request, slot, pop.as_ref());
                    ctx.slots.active_populations.push(pop);
                }
                Err(refusal) => {
                    if let Some(target) = ctx.slots.pop_slots.get_mut(member_idx.0) {
                        *target = ProjectPopulationSlot::Refused(refusal);
                    }
                }
            }
        }
    }

    /// Collects or reuses closed project populations, coalescing requests that share identical
    /// inventory inputs into one union collection pass (falling back to per-request exact `wanted`
    /// collection if the union returns an error or refused files).
    fn collect_request_populations<O>(
        &self,
        run: &CrossFileRun<'_, E::Host, O>,
        coord_store: &mut <E::Stores as StoreFactory>::Store,
        joined: &JoinedHandovers<<E::Stores as StoreFactory>::Store>,
        retained: &mut ClosedPopulations<
            <<E::Stores as StoreFactory>::Store as PackTables>::Packed,
        >,
    ) -> CollectedRequests<<<E::Stores as StoreFactory>::Store as PackTables>::Packed>
    where
        O: FileProject,
    {
        let mut per_req_wanted: Vec<Vec<ryo_relations::catalog::types::Relation>> = Vec::new();
        let mut groups: Vec<CoalescedCollectionGroup> = Vec::new();
        for (req_idx, req) in run.requests.iter().enumerate() {
            let mut wanted = Vec::new();
            for closed_rule in req.rules {
                for rel in self
                    .framing
                    .project_relations_for_rule(req.programs, closed_rule.rule)
                {
                    wanted.push(rel);
                }
            }
            wanted.sort_unstable();
            wanted.dedup();
            if !wanted.is_empty() {
                if per_req_wanted.is_empty() {
                    per_req_wanted.resize_with(run.requests.len(), Vec::new);
                }
                let digest =
                    DigestState::digest_inventory(&req.inputs, req.inventory_files, joined);
                let req_index = RequestIndex(req_idx);
                if let Some(group) = groups.iter_mut().find(|group| {
                    run.requests.get(group.representative.0).is_some_and(|rep| {
                        same_collection_inputs(
                            &rep.inputs,
                            group.inputs_digest,
                            &req.inputs,
                            digest,
                        ) == InputMatch::Same
                    })
                }) {
                    group.members.push(req_index);
                    group.union_wanted.extend(wanted.iter().copied());
                } else {
                    groups.push(CoalescedCollectionGroup {
                        representative: req_index,
                        inputs_digest: digest,
                        members: vec![req_index],
                        union_wanted: wanted.clone(),
                    });
                }
                if let Some(slot) = per_req_wanted.get_mut(req_idx) {
                    *slot = wanted;
                }
            }
        }
        if groups.is_empty() {
            return CollectedRequests {
                active_populations: Vec::new(),
                pop_slots: vec![ProjectPopulationSlot::None; run.requests.len()],
                dependencies: Vec::new(),
                unread: Vec::new(),
            };
        }

        let mut ctx = PopulationCollectContext {
            run,
            per_req_wanted: &per_req_wanted,
            coord_store,
            joined,
            retained,
            slots: CollectedRequestSlots::empty(Count::from(run.requests.len())),
        };
        for group in groups {
            self.resolve_coalesced_group(group, &mut ctx);
        }

        CollectedRequests {
            active_populations: ctx.slots.active_populations,
            pop_slots: ctx.slots.pop_slots,
            dependencies: ctx
                .slots
                .dependencies_by_req
                .into_iter()
                .flatten()
                .collect(),
            unread: ctx.slots.unread_by_req.into_iter().flatten().collect(),
        }
    }
}

impl<E> CrossFile for CrossFileService<E>
where
    E: CrossFileEnv,
{
    type Store = <E::Stores as StoreFactory>::Store;
    type Host = E::Host;
    type Instruments = E::Instruments;
    type Symbols = E::Symbols;
    type Projector = E::Projector;
    type Dictionaries = E::Dictionaries;

    fn project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> PopulationFor<E>
    where
        O: FileProject,
    {
        self.population
            .build_project_population(programs, selected, &inputs)
    }

    fn handover(
        &self,
        prefix: &ryo_symbols::lookup::types::FrozenDictionary,
        absent: crate::scan::concepts::answers::types::AbsentWord,
        vocabularies: &[super::concepts::carry::types::TransferVocabulary<'_>],
    ) -> Handover<Self::Store> {
        Handover::new(prefix, absent, vocabularies, &self.dictionaries)
    }

    /// Open the worker's per-file intake and borrow its handover until the sink drops.
    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl crate::scan::interface::CrossFileSink<Self::Store, Self::Instruments> + 'a {
        self.carry.file(handover)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.carry.finalize_handover(handover);
    }

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        handed: Handovers<Self::Store>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + CrossFileSource,
    {
        let phase_start = self.instruments.enter(CrossFilePoint::CrossFile.into());
        let mut coord_store = self.stores.worker(WorkerShare(Count::from(1_usize)));
        let base_prefix = run
            .requests
            .first()
            .map(|req| ryo_programs::symbols(req.programs));
        let mut joined = match self
            .carry
            .join_handovers(handed, base_prefix, &mut coord_store)
        {
            Ok(joined) => joined,
            Err(_err) => {
                self.instruments.leave(phase_start, &[]);
                return Err(CrossFileError::WorkersFailed);
            }
        };

        let collected = self.collect_request_populations(&run, &mut coord_store, &joined, retained);
        // Release the coordinator store, LanguageNotes, and ManifestText before shard evaluation.
        drop(coord_store);
        joined.clear_collection_inputs();
        let work_plan = self
            .framing
            .plan_work_groups(&run, &collected.pop_slots, &joined);

        let share_start = self.instruments.enter(CrossFilePoint::Share.into());
        let shared_words = self.dictionaries.freeze(std::mem::replace(
            &mut joined.words,
            self.dictionaries
                .layer(&ryo_symbols::lookup::types::FrozenDictionary::default()),
        ));
        self.instruments.leave(share_start, &[]);

        let spread_result = {
            let data = ShardData {
                run: &run,
                joined: &joined,
                shared_words: &shared_words,
                active_populations: &collected.active_populations,
                tracker: &work_plan.tracker,
                groups: &work_plan.groups,
            };
            let runner = |ordinal, width| self.evaluate.run_shard(&data, ordinal, width);
            let jobs = CrossFileJobs::new(
                Count::from(work_plan.groups.len()),
                run.registered_work,
                runner,
            );
            self.spread.spread(jobs)
        };

        self.last_reader.release_all(&work_plan.tracker, &joined);
        drop(work_plan);
        drop(shared_words);
        drop(joined);
        let CollectedRequests {
            active_populations,
            pop_slots,
            dependencies,
            unread,
        } = collected;
        drop(active_populations);
        drop(pop_slots);

        let rules = spread_result?.into_ordered();
        let total_rows: u64 = rules
            .iter()
            .map(|entry| match &entry.answer {
                RuleAnswer::Rows { rows, .. } => {
                    u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
                }
                RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => {
                    0_u64
                }
            })
            .sum();
        self.instruments.leave(
            phase_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(total_rows),
            }],
        );
        Ok(CrossFileAnswers {
            rules,
            dependencies,
            unread: unread.into_boxed_slice(),
        })
    }
}
