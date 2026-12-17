//! Cross-file coordination, project reuse and worker dispatch.
use super::concepts::carry::interface::JoinServicePort;
use super::concepts::carry::types::SeedPrefix;
use super::concepts::population::interface::PopulationReadServicePort as _;
use super::interface::{CrossFileSessionServicePort, ProjectSessionServicePort};
use super::types::PopulationCollectContext;
use crate::cross_file::concepts::carry::types::TransferSeed;
use crate::cross_file::concepts::evaluate::interface::ShardServicePort as _;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{ClosedPopulations, Handover, TransferVocabulary};
use core::ops::Deref;
use rustc_hash::FxHashMap;

use super::concepts::framing::types::{RequestIndex, ShardData};
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::population::interface::PopulationServicePort;
use super::concepts::population::types::{
    CollectedPopulation, CollectedRequests, InventoryInputsDigest, ProjectPopulationSlot,
};
use super::concepts::project_collect::interface::CollectSessionServicePort as _;
use super::concepts::project_collect::types::{
    ActivePopulation, ClosedCollectRequest, ObservationFreshness,
};
use super::errors::CrossFileError;
use super::interface::CrossFileServicePort;
use super::types::CrossFileParts;
use super::types::{
    CrossFileAnswers, CrossFilePoint, CrossFileRun, CrossFileWorkers, Handovers, ProjectAuthority,
    ProjectInputs, RequestDependencies, RequestUnread,
};
use crate::cross_file::concepts::carry::interface::CarryServicePort;
use crate::cross_file::concepts::evaluate::interface::EvaluateServicePort;
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use crate::scan::types::AbsentWord;
use crate::source_read::interface::SourceReadServicePort;
use crate::spread::interface::DispatchServicePort as _;
use crate::spread::interface::SpreadServicePort;
use crate::spread::types::CrossFileJobs;

use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::types::RuleAnswer;

use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::RequestPlace;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use super::types::CollectedRequestSlots;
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
fn same_collection_inputs(
    left: &ProjectInputs<'_>,
    left_digest: InventoryInputsDigest,
    right: &ProjectInputs<'_>,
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
    union_wanted: Vec<Relation>,
}

impl<P> CollectedRequestSlots<P>
where
    P: Send + Sync + 'static,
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
        req_place: RequestPlace,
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

impl<S: Tables, H, O: FileProject, C: ProjectCollectServicePort>
    PopulationCollectContext<'_, S, H, O, C>
{
    /// Collects one coalesced request group using its union `wanted` set, falling back to exact
    /// per-member collection if distinct subsets hit a refusal or unread file.
    fn resolve_coalesced_group(&mut self, mut group: CoalescedCollectionGroup) {
        group.union_wanted.sort_unstable();
        group.union_wanted.dedup();
        let Some(rep_req) = self.run.requests.get(group.representative.0) else {
            return;
        };
        let has_distinct_subsets = group.members.iter().any(|&idx| {
            self.per_req_wanted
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
                joined: self.joined,
                wanted: &group.union_wanted,
            };
            Some(
                C::Session::<'_, S, O>::from((
                    self.project_collect,
                    (&mut *self.coord_store, rep_req.observe),
                ))
                .ensure_closed_population(&union_collect, self.retained),
            )
        };
        match union_outcome {
            Some(Ok(ActivePopulation(pop)))
                if (!has_distinct_subsets || pop.refused.is_empty())
                    && group.members.iter().all(|&member_idx| {
                        member_idx == group.representative
                            || self
                                .run
                                .requests
                                .get(member_idx.0)
                                .is_some_and(|member_req| {
                                    ObservationFreshness::from((
                                        member_req.observe,
                                        pop.observed.as_slice(),
                                    )) == ObservationFreshness::Fresh
                                })
                    }) =>
            {
                let slot = Count::from(self.slots.active_populations.len());
                for &member_idx in &group.members {
                    if let Some(member_req) = self.run.requests.get(member_idx.0) {
                        self.slots.record_member(
                            member_idx,
                            member_req.request,
                            slot,
                            pop.as_ref(),
                        );
                    }
                }
                self.slots.active_populations.push(pop);
            }
            Some(Err(refusal)) if !has_distinct_subsets => {
                // A refusal has no receipt to verify against a second observer.
                // The group starts with its representative, whose result is already known.
                if let Some((first, other)) = group.members.split_first() {
                    if let Some(target) = self.slots.pop_slots.get_mut(first.0) {
                        *target = ProjectPopulationSlot::Refused(refusal);
                    }
                    self.collect_group_members_individually(other);
                }
            }
            None | Some(Ok(_) | Err(_)) => {
                self.collect_group_members_individually(&group.members);
            }
        }
    }

    /// Collects each member request in `members` with its own exact `wanted` relation subset.
    fn collect_group_members_individually(&mut self, members: &[RequestIndex]) {
        for &member_idx in members {
            let (Some(member_req), Some(member_wanted)) = (
                self.run.requests.get(member_idx.0),
                self.per_req_wanted.get(member_idx.0),
            ) else {
                continue;
            };
            let collect_req = ClosedCollectRequest {
                inputs: &member_req.inputs,
                inventory_files: member_req.inventory_files,
                joined: self.joined,
                wanted: member_wanted,
            };
            match C::Session::<'_, S, O>::from((
                self.project_collect,
                (&mut *self.coord_store, member_req.observe),
            ))
            .ensure_closed_population(&collect_req, self.retained)
            {
                Ok(ActivePopulation(pop)) => {
                    let slot = Count::from(self.slots.active_populations.len());
                    self.slots
                        .record_member(member_idx, member_req.request, slot, pop.as_ref());
                    self.slots.active_populations.push(pop);
                }
                Err(refusal) => {
                    if let Some(target) = self.slots.pop_slots.get_mut(member_idx.0) {
                        *target = ProjectPopulationSlot::Refused(refusal);
                    }
                }
            }
        }
    }
}
/// An edge-selected policy and recorder, or a scoped loan on the selected policy.
pub(super) struct CrossFileService<P, I> {
    /// Constant for the life of the service or loan.
    selected: P,
    /// The selected recorder, or invocation-specific binding on a loan.
    binding: I,
}
impl<P, I> From<(P, I)> for CrossFileService<P, I> {
    fn from((selected, binding): (P, I)) -> Self {
        Self { selected, binding }
    }
}
impl<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>
    CrossFileService<
        CrossFileParts<
            CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
            Population,
            D,
            Spread,
        >,
        I,
    >
where
    A: Deref<Target = F> + Send + Sync,
    F: StoreFactory + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Transfer: CarryServicePort<D>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    Shard: EvaluateServicePort<F>,
    Readers: LastReaderServicePort,
    D: InternServicePort<Instruments = I>,
    Spread: SpreadServicePort<F::Store>,
    I: Instruments,
{
    /// Install each worker and the selected recorder exactly once.
    pub(super) fn new(
        population: Population,
        workers: CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
        dictionaries: D,
        spread: Spread,
        instruments: I,
    ) -> Self {
        Self {
            selected: CrossFileParts {
                workers,
                population,
                dictionaries,
                spread,
            },
            binding: instruments,
        }
    }
}
impl<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I> CrossFileServicePort
    for CrossFileService<
        CrossFileParts<
            CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
            Population,
            D,
            Spread,
        >,
        I,
    >
where
    A: Deref<Target = F> + Send + Sync,
    F: StoreFactory + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Transfer: CarryServicePort<D>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    Shard: EvaluateServicePort<F>,
    Readers: LastReaderServicePort,
    D: InternServicePort<Instruments = I>,
    Spread: SpreadServicePort<F::Store>,
    I: Instruments,
{
    type Population = Population::Population;
    type Store = F::Store;
    type Stores = F;
    type Instruments = I;
    type Dictionaries = D;
    type Project<'a, O>
        = CrossFileService<&'a Self, &'a O>
    where
        Self: 'a,
        O: FileProject + 'a;
    type Session<'a, H, O>
        = CrossFileService<&'a Self, CrossFileRun<'a, H, O>>
    where
        Self: 'a,
        H: HostTables + 'a,
        O: FileProject + SourceReadServicePort + 'a;
    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
    ) -> Handover<Self::Store> {
        Handover::from((
            TransferSeed(prefix, absent),
            vocabularies,
            &self.selected.dictionaries,
        ))
    }

    /// Open the worker's per-file intake and borrow its handover until the sink drops.
    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a {
        self.selected.workers.carry.file(handover)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.selected.workers.carry.finalize_handover(handover);
    }
}
impl<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I, O: FileProject>
    ProjectSessionServicePort<Population::Population>
    for CrossFileService<
        &CrossFileService<
            CrossFileParts<
                CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
                Population,
                D,
                Spread,
            >,
            I,
        >,
        &O,
    >
where
    A: Deref<Target = F> + Send + Sync,
    F: StoreFactory + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Transfer: CarryServicePort<D>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    Shard: EvaluateServicePort<F>,
    Readers: LastReaderServicePort,
    D: InternServicePort<Instruments = I>,
    Spread: SpreadServicePort<F::Store>,
    I: Instruments,
{
    fn project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_>,
    ) -> Population::Population {
        Population::Session::from((&self.selected.selected.population, self.binding))
            .build_project_population(programs, selected, &inputs)
    }
}
impl<
    A,
    F,
    Population,
    Transfer,
    Collect,
    Frame,
    Shard,
    Readers,
    D,
    Spread,
    I,
    H: HostTables,
    O: FileProject + SourceReadServicePort,
>
    CrossFileService<
        &CrossFileService<
            CrossFileParts<
                CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
                Population,
                D,
                Spread,
            >,
            I,
        >,
        CrossFileRun<'_, H, O>,
    >
where
    A: Deref<Target = F> + Send + Sync,
    F: StoreFactory + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Transfer: CarryServicePort<D>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    Shard: EvaluateServicePort<F>,
    Readers: LastReaderServicePort,
    D: InternServicePort<Instruments = I>,
    Spread: SpreadServicePort<F::Store>,
    I: Instruments,
{
    /// Collects or reuses closed project populations, coalescing requests that share identical
    /// inventory inputs into one union collection pass (falling back to per-request exact `wanted`
    /// collection if the union returns an error or refused files).
    fn collect_request_populations(
        &self,
        coord_store: &mut F::Store,
        joined: &JoinedHandovers<F::Store>,
        retained: &mut ClosedPopulations<<F::Store as PackTables>::Packed>,
    ) -> CollectedRequests<<F::Store as PackTables>::Packed>
    where
        O: FileProject,
    {
        let run = &self.binding;
        let workers = &self.selected.selected.workers;
        let mut per_req_wanted: Vec<Vec<Relation>> = Vec::new();
        let mut groups: Vec<CoalescedCollectionGroup> = Vec::new();
        for (req_idx, req) in run.requests.iter().enumerate() {
            let mut wanted = Vec::new();
            for closed_rule in req.rules {
                for rel in workers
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
                    InventoryInputsDigest::from((&req.inputs, req.inventory_files, joined));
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
            project_collect: &workers.project_collect,
            run,
            per_req_wanted: &per_req_wanted,
            coord_store,
            joined,
            retained,
            slots: CollectedRequestSlots::empty(Count::from(run.requests.len())),
        };
        for group in groups {
            ctx.resolve_coalesced_group(group);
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

impl<
    A,
    F,
    Population,
    Transfer,
    Collect,
    Frame,
    Shard,
    Readers,
    D,
    Spread,
    I,
    H: HostTables,
    O: FileProject + SourceReadServicePort,
> CrossFileSessionServicePort<F::Store>
    for CrossFileService<
        &CrossFileService<
            CrossFileParts<
                CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
                Population,
                D,
                Spread,
            >,
            I,
        >,
        CrossFileRun<'_, H, O>,
    >
where
    A: Deref<Target = F> + Send + Sync,
    F: StoreFactory + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Transfer: CarryServicePort<D>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    Shard: EvaluateServicePort<F>,
    Readers: LastReaderServicePort,
    D: InternServicePort<Instruments = I>,
    Spread: SpreadServicePort<F::Store>,
    I: Instruments,
{
    fn cross_file(
        self,
        handed: Handovers<F::Store>,
        retained: &mut ClosedPopulations<<F::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<F::Store>, CrossFileError> {
        let selected = &self.selected.selected;
        let workers = &selected.workers;
        let kit = &self.selected.binding;
        let run = &self.binding;
        let phase_start = kit.enter(CrossFilePoint::CrossFile.into());
        let mut coord_store = workers.stores.worker(WorkerShare(Count::from(1_usize)));
        let base_prefix = run.requests.first().map_or(SeedPrefix::Empty, |req| {
            SeedPrefix::Program(ProgramSymbolsView::from(req.programs).0)
        });
        let mut joined = match Transfer::Join::from((&workers.carry, &mut coord_store))
            .join_handovers(handed, base_prefix)
        {
            Ok(joined) => joined,
            Err(_err) => {
                kit.leave(phase_start, &[]);
                return Err(CrossFileError::WorkersFailed);
            }
        };

        let collected = self.collect_request_populations(&mut coord_store, &joined, retained);
        // Release the coordinator store, LanguageNotes, and ManifestText before shard evaluation.
        drop(coord_store);
        joined.notes = FxHashMap::default();
        joined.manifests = FxHashMap::default();
        let work_plan = workers
            .framing
            .plan_work_groups(run, &collected.pop_slots, &joined);

        let share_start = kit.enter(CrossFilePoint::Share.into());
        let shared_words = selected.dictionaries.freeze(std::mem::replace(
            &mut joined.words,
            selected.dictionaries.layer(&FrozenDictionary::default()),
        ));
        kit.leave(share_start, &[]);

        let spread_result = {
            let data = ShardData {
                run: run,
                joined: &joined,
                shared_words: &shared_words,
                active_populations: &collected.active_populations,
                tracker: &work_plan.tracker,
                groups: &work_plan.groups,
            };
            let runner = |ordinal, width| {
                Shard::Shard::from((&workers.evaluate, &data)).run_shard(ordinal, width)
            };
            let jobs = CrossFileJobs {
                group_count: Count::from(work_plan.groups.len()),
                registered_work: run.registered_work,
            };
            Spread::Session::from((&selected.spread, runner)).spread(jobs)
        };

        workers.last_reader.release_all(&work_plan.tracker, &joined);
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

        let rules = match spread_result {
            Ok(value) => Vec::from(value),
            Err(error) => {
                kit.leave(phase_start, &[]);
                return Err(error);
            }
        };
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
        kit.leave(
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
