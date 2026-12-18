//! Cross-file coordination, project reuse and worker dispatch.
use super::concepts::carry::interface::JoinServicePort as _;
use super::concepts::carry::types::SeedPrefix;
use super::concepts::population::interface::PopulationReadServicePort as _;
use super::interface::{CrossFileSessionServicePort, ProjectSessionServicePort};
use crate::cross_file::concepts::carry::types::TransferSeed;
use crate::cross_file::concepts::evaluate::interface::ShardServicePort as _;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{
    ClosedPopulations, CollectedPopulation, Handover, InventoryInputsDigest, ProjectPopulationSlot,
    RequestFile, TransferVocabulary,
};
use core::ops::Deref;
use rustc_hash::FxHashMap;

use super::concepts::framing::types::{RequestIndex, ShardData};
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::population::interface::PopulationServicePort;
use super::concepts::population::types::CollectedRequests;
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
use crate::answers::types::AbsentWord;
use crate::cross_file::concepts::carry::interface::CarryServicePort;
use crate::cross_file::concepts::evaluate::interface::EvaluateServicePort;
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::last_reader::interface::{
    HandoverRetentionServicePort as _, LastReaderServicePort,
};
use crate::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use crate::source_read::interface::SourceReadServicePort;
use crate::spread::interface::DispatchServicePort as _;
use crate::spread::interface::SpreadServicePort;
use crate::spread::types::CrossFileJobs;

use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::types::RuleAnswer;

use crate::scan::errors::FileRefusal;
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
use std::sync::Arc;

/// Mutable accumulators populated while resolving coalesced closed-project populations.
struct CollectedRequestSlots<P>
where
    P: Send + Sync + 'static,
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

/// Per-request wanted relation lists paired with coalesced closed-project collection groups.
struct CoalescedPlan {
    /// Per-request sorted deduplicated wanted relations (`empty` when no request wants any).
    per_req_wanted: Vec<Vec<Relation>>,
    /// Coalesced request groups sharing identical inventory inputs.
    groups: Vec<CoalescedCollectionGroup>,
}

/// Whether requests inside a coalesced group share the exact union or request distinct subsets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WantedSubsets {
    /// Every request in the group asks for the full union wanted set.
    Shared,
    /// At least one request asks for a strict subset of the group union.
    Distinct,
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

/// Allocates empty per-request slots sized for `req_count`.
fn empty_request_slots<P>(req_count: Count) -> CollectedRequestSlots<P>
where
    P: Send + Sync + 'static,
{
    let len = usize::from(req_count);
    CollectedRequestSlots {
        active_populations: Vec::new(),
        pop_slots: vec![ProjectPopulationSlot::None; len],
        dependencies_by_req: vec![None; len],
        unread_by_req: vec![None; len],
    }
}

/// Records one collected population into `slots`.
fn record_collected_member<P>(
    slots: &mut CollectedRequestSlots<P>,
    req_idx: RequestIndex,
    req_place: RequestPlace,
    slot: Count,
    pop: &CollectedPopulation<P>,
) where
    P: Send + Sync + 'static,
{
    if let Some(target) = slots.pop_slots.get_mut(req_idx.0) {
        *target = ProjectPopulationSlot::Active(slot);
    }
    if let Some(dep_slot) = slots.dependencies_by_req.get_mut(req_idx.0) {
        *dep_slot = Some(RequestDependencies {
            request: req_place,
            consulted: pop.consulted.clone(),
            observed: pop.observed.clone(),
        });
    }
    if !pop.refused.is_empty()
        && let Some(unread_slot) = slots.unread_by_req.get_mut(req_idx.0)
    {
        *unread_slot = Some(RequestUnread {
            request: req_place,
            files: pop.refused.clone().into_boxed_slice(),
        });
    }
}

/// Records the outcome of collecting an exact-subset fallback member into `slots`.
fn record_fallback_outcome<P>(
    slots: &mut CollectedRequestSlots<P>,
    member_idx: RequestIndex,
    member_place: RequestPlace,
    outcome: Result<ActivePopulation<P>, FileRefusal>,
) where
    P: Send + Sync + 'static,
{
    match outcome {
        Ok(ActivePopulation(pop)) => {
            let slot = Count::from(slots.active_populations.len());
            record_collected_member(slots, member_idx, member_place, slot, pop.as_ref());
            slots.active_populations.push(pop);
        }
        Err(refusal) => {
            if let Some(target) = slots.pop_slots.get_mut(member_idx.0) {
                *target = ProjectPopulationSlot::Refused(refusal);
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
    /// Plans coalesced request groups sharing identical closed-project collection inputs.
    fn plan_coalesced_groups(&self, joined: &JoinedHandovers<F::Store>) -> CoalescedPlan {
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
        CoalescedPlan {
            per_req_wanted,
            groups,
        }
    }

    /// Collects or reuses closed project populations, coalescing requests that share identical
    /// inventory inputs into one union collection pass (falling back to per-request exact `wanted`
    /// collection if the union returns an error or refused files).
    fn collect_request_populations(
        &self,
        joined: &JoinedHandovers<F::Store>,
        retained: &mut ClosedPopulations<<F::Store as PackTables>::Packed>,
    ) -> CollectedRequests<<F::Store as PackTables>::Packed>
    where
        O: FileProject,
    {
        let run = &self.binding;
        let workers = &self.selected.selected.workers;
        let CoalescedPlan {
            per_req_wanted,
            groups,
        } = self.plan_coalesced_groups(joined);
        if groups.is_empty() {
            return CollectedRequests {
                active_populations: Vec::new(),
                pop_slots: vec![ProjectPopulationSlot::None; run.requests.len()],
                dependencies: Vec::new(),
                unread: Vec::new(),
            };
        }

        let mut coord_store = workers.stores.worker(WorkerShare(Count::from(1_usize)));
        let mut slots = empty_request_slots(Count::from(run.requests.len()));
        for mut group in groups {
            group.union_wanted.sort_unstable();
            group.union_wanted.dedup();
            let Some(rep_req) = run.requests.get(group.representative.0) else {
                continue;
            };
            let subsets = if group.members.iter().any(|&idx| {
                per_req_wanted
                    .get(idx.0)
                    .is_some_and(|member_wanted| member_wanted != &group.union_wanted)
            }) {
                WantedSubsets::Distinct
            } else {
                WantedSubsets::Shared
            };
            let union_will_refuse_files = subsets == WantedSubsets::Distinct
                && rep_req.inventory_files.iter().any(|file| {
                    matches!(
                        file,
                        RequestFile::Unread { .. } | RequestFile::Absent { .. }
                    )
                });
            let union_outcome = if union_will_refuse_files {
                None
            } else {
                let union_collect = ClosedCollectRequest {
                    inputs: &rep_req.inputs,
                    inventory_files: rep_req.inventory_files,
                    joined,
                    wanted: &group.union_wanted,
                };
                Some(
                    Collect::Session::<'_, F::Store, O>::from((
                        &workers.project_collect,
                        (&mut coord_store, rep_req.observe),
                    ))
                    .ensure_closed_population(&union_collect, retained),
                )
            };
            let fallback_members =
                self.classify_group_outcome(union_outcome, &group, subsets, &mut slots);
            for &member_idx in fallback_members {
                let (Some(member_req), Some(member_wanted)) = (
                    run.requests.get(member_idx.0),
                    per_req_wanted.get(member_idx.0),
                ) else {
                    continue;
                };
                let collect_req = ClosedCollectRequest {
                    inputs: &member_req.inputs,
                    inventory_files: member_req.inventory_files,
                    joined,
                    wanted: member_wanted,
                };
                let outcome = Collect::Session::<'_, F::Store, O>::from((
                    &workers.project_collect,
                    (&mut coord_store, member_req.observe),
                ))
                .ensure_closed_population(&collect_req, retained);
                record_fallback_outcome(&mut slots, member_idx, member_req.request, outcome);
            }
        }
        drop(coord_store);

        CollectedRequests {
            active_populations: slots.active_populations,
            pop_slots: slots.pop_slots,
            dependencies: slots.dependencies_by_req.into_iter().flatten().collect(),
            unread: slots.unread_by_req.into_iter().flatten().collect(),
        }
    }

    /// Resolves whether a coalesced union outcome applies to the whole group or returns fallback members.
    fn classify_group_outcome<'g>(
        &self,
        union_outcome: Option<
            Result<ActivePopulation<<F::Store as PackTables>::Packed>, FileRefusal>,
        >,
        group: &'g CoalescedCollectionGroup,
        subsets: WantedSubsets,
        slots: &mut CollectedRequestSlots<<F::Store as PackTables>::Packed>,
    ) -> &'g [RequestIndex]
    where
        O: FileProject,
    {
        let requests = self.binding.requests;
        match union_outcome {
            Some(Ok(ActivePopulation(pop)))
                if (subsets == WantedSubsets::Shared || pop.refused.is_empty())
                    && group.members.iter().all(|&member_idx| {
                        member_idx == group.representative
                            || requests.get(member_idx.0).is_some_and(|member_req| {
                                ObservationFreshness::from((
                                    member_req.observe,
                                    pop.observed.as_slice(),
                                )) == ObservationFreshness::Fresh
                            })
                    }) =>
            {
                let slot = Count::from(slots.active_populations.len());
                for &member_idx in &group.members {
                    if let Some(member_req) = requests.get(member_idx.0) {
                        record_collected_member(
                            slots,
                            member_idx,
                            member_req.request,
                            slot,
                            pop.as_ref(),
                        );
                    }
                }
                slots.active_populations.push(pop);
                &[]
            }
            Some(Err(refusal)) if subsets == WantedSubsets::Shared => {
                // A refusal has no receipt to verify against a second observer.
                // The group starts with its representative, whose result is already known.
                if let Some((first, other)) = group.members.split_first() {
                    if let Some(target) = slots.pop_slots.get_mut(first.0) {
                        *target = ProjectPopulationSlot::Refused(refusal);
                    }
                    other
                } else {
                    &[]
                }
            }
            None | Some(Ok(_) | Err(_)) => &group.members,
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
    ) -> Result<CrossFileAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
        let selected = &self.selected.selected;
        let workers = &selected.workers;
        let kit = &self.selected.binding;
        let run = &self.binding;
        let phase_start = kit.enter(CrossFilePoint::CrossFile.into());
        let base_prefix = run.requests.first().map_or(SeedPrefix::Empty, |req| {
            SeedPrefix::Program(ProgramSymbolsView::from(req.programs).0)
        });
        let mut joined = {
            let mut coord_store = workers.stores.worker(WorkerShare(Count::from(1_usize)));
            match Transfer::Join::from((&workers.carry, &mut coord_store))
                .join_handovers(handed, base_prefix)
            {
                Ok(joined) => joined,
                Err(_err) => {
                    kit.leave(phase_start, &[]);
                    return Err(CrossFileError::WorkersFailed);
                }
            }
        };

        let collected = self.collect_request_populations(&joined, retained);
        // Release LanguageNotes and ManifestText before shard evaluation.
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

        let retention = Readers::Retention::from((
            &workers.last_reader,
            work_plan.tracker,
            std::mem::take(&mut joined.blocks),
            std::mem::take(&mut joined.frontiers),
        ));
        let spread_result = {
            let data = ShardData {
                run,
                joined: &joined,
                shared_words: &shared_words,
                active_populations: &collected.active_populations,
                groups: &work_plan.groups,
            };
            let runner = |ordinal, width| {
                Shard::Shard::from((&workers.evaluate, &data, &retention)).run_shard(ordinal, width)
            };
            let jobs = CrossFileJobs {
                group_count: Count::from(work_plan.groups.len()),
                registered_work: run.registered_work,
            };
            Spread::Session::from((&selected.spread, runner)).spread(jobs)
        };

        retention.release_all();
        drop(retention);
        drop(work_plan.groups);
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
        let total_rows = CountAmount::from(
            rules
                .iter()
                .map(|entry| match &entry.answer {
                    RuleAnswer::Rows { rows, .. } => {
                        u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
                    }
                    RuleAnswer::Empty { .. }
                    | RuleAnswer::Refused(_)
                    | RuleAnswer::SyntaxRejected => 0_u64,
                })
                .sum::<u64>(),
        );
        kit.leave(
            phase_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: total_rows,
            }],
        );
        Ok(CrossFileAnswers {
            rules,
            dependencies,
            unread: unread.into_boxed_slice(),
        })
    }
}
