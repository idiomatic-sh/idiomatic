//! Cross-file coordination, project reuse and worker dispatch.
use super::concepts::carry::interface::{CarryServicePort, JoinServicePort as _};
use super::concepts::carry::types::{SeedPrefix, SeededHandover, TransferSeed};
use super::concepts::evaluate::interface::{EvaluateServicePort, ShardServicePort as _};
use super::concepts::framing::interface::FramingServicePort;
use super::concepts::framing::types::{RequestIndex, ShardData, WorkEntry};
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::last_reader::interface::{
    HandoverRetentionServicePort as _, LastReaderServicePort,
};
use super::concepts::population::interface::{
    PopulationReadServicePort as _, PopulationServicePort,
};
use super::concepts::population::types::CollectedRequests;
use super::concepts::project_collect::interface::ProjectCollectServicePort;
use super::concepts::project_collect::types::{
    ActivePopulation, ClosedCollectRequest, ObservationFreshness,
};
use super::errors::CrossFileError;
use super::interface::{
    CrossFileServicePort, CrossFileSessionServicePort, ProjectSessionServicePort,
};
use super::schema::CrossFileCount;
use super::types::{
    AuthorityMatch, ClosedPopulations, CollectedPopulation, CrossFileAnswers, CrossFilePoint,
    CrossFileRun, CrossFileWorkers, Handover, Handovers, InputMatch, InventoryInputsDigest,
    ProjectAuthority, ProjectInputs, ProjectPopulationSlot, RequestDependencies, RequestFile,
    RequestUnread, TransferVocabulary, WantedSubsets,
};
use crate::answers::types::AbsentWord;
use crate::cross_file::concepts::project_collect::interface::CollectSessionServicePort as _;
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::errors::FileRefusal;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::{RequestPlace, RuleAnswer};
use crate::shard_spread::interface::{DispatchServicePort as _, ShardSpreadServicePort};
use crate::shard_spread::types::{CrossFileJobs, JobAnswers};
use crate::source_read::interface::SourceReadServicePort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::Deref;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::{ProgramSymbolsView, Programs};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::{interface::InternServicePort, types::Dictionary};
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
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

/// Compares two [`ProjectAuthority`] values by value.
fn same_project_authority(
    left: ProjectAuthority<'_>,
    right: ProjectAuthority<'_>,
) -> AuthorityMatch {
    match (left, right) {
        (ProjectAuthority::Given, ProjectAuthority::Given) => AuthorityMatch::Same,
        (ProjectAuthority::Disk(lhs), ProjectAuthority::Disk(rhs)) if lhs == rhs => {
            AuthorityMatch::Same
        }
        (ProjectAuthority::Disk(_) | ProjectAuthority::Given, ProjectAuthority::Disk(_))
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

/// Union collection decision for a coalesced request group.
struct UnionPolicy {
    /// Whether members share identical wanted sets or distinct subsets.
    subsets: WantedSubsets,
    /// Whether to attempt a union collection before per-member fallback.
    attempt_union: Presence,
}

/// Converts per-request accumulators into finalized [`CollectedRequests`].
fn finish_collected_requests<P>(slots: CollectedRequestSlots<P>) -> CollectedRequests<P>
where
    P: Send + Sync + 'static,
{
    CollectedRequests {
        active_populations: slots.active_populations,
        pop_slots: slots.pop_slots,
        dependencies: slots.dependencies_by_req.into_iter().flatten().collect(),
        unread: slots.unread_by_req.into_iter().flatten().collect(),
    }
}

/// Coordinator service owning worker sub-services, population planner, dictionaries, scheduler,
/// and measurement observer for cross-file runs.
pub(super) struct CrossFileService<
    A,
    Population,
    Transfer,
    Collect,
    Frame,
    Shard,
    Readers,
    D,
    Spread,
    I,
> {
    /// Worker policies.
    workers: CrossFileWorkers<A, Transfer, Collect, Frame, Shard, Readers>,
    /// Project population builder.
    population: Population,
    /// Coordinator word dictionary service.
    dictionaries: D,
    /// Shard work-distribution scheduler.
    spread: Spread,
    /// Measurement observer for cross-file coordinator phases.
    instruments: I,
}

/// Scoped reader constructing a per-file [`PopulationServicePort::Population`] with one observer.
pub(super) struct CrossFileProjectReader<'a, Owner, O> {
    /// Owning cross-file service.
    owner: &'a Owner,
    /// Live entry observer for population construction.
    observe: &'a O,
}

/// Scoped cross-file execution writer running one [`CrossFileRun`] to completion.
pub(super) struct CrossFileRunWriter<'a, Owner, H, O> {
    /// Owning cross-file service.
    owner: &'a Owner,
    /// Request inputs, bindings, and host/source providers for this call.
    run: CrossFileRun<'a, H, O>,
}

impl<'a, Owner, O> CrossFileProjectReader<'a, Owner, O> {
    /// Binds owning cross-file coordinator service and live entry observer.
    pub(super) const fn with(owner: &'a Owner, observe: &'a O) -> Self {
        Self { owner, observe }
    }
}

impl<'a, Owner, H, O> CrossFileRunWriter<'a, Owner, H, O> {
    /// Binds owning cross-file coordinator service and run inputs for one execution.
    pub(super) const fn with(owner: &'a Owner, run: CrossFileRun<'a, H, O>) -> Self {
        Self { owner, run }
    }
}

impl<'a, Owner, O> From<(&'a Owner, &'a O)> for CrossFileProjectReader<'a, Owner, O> {
    fn from((owner, observe): (&'a Owner, &'a O)) -> Self {
        Self::with(owner, observe)
    }
}

impl<'a, Owner, H, O> From<(&'a Owner, CrossFileRun<'a, H, O>)>
    for CrossFileRunWriter<'a, Owner, H, O>
{
    fn from((owner, run): (&'a Owner, CrossFileRun<'a, H, O>)) -> Self {
        Self::with(owner, run)
    }
}

impl<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>
    CrossFileService<A, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>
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
    Spread: ShardSpreadServicePort<F::Store>,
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
            workers,
            population,
            dictionaries,
            spread,
            instruments,
        }
    }

    /// Freezes the joined dictionary into shared immutable storage under the `Share` span.
    fn freeze_shared_words(&self, words: &mut Dictionary) -> FrozenDictionary {
        let start = self.instruments.enter(CrossFilePoint::Share.into());
        let empty = self.dictionaries.layer(&FrozenDictionary::default());
        let shared = self.dictionaries.freeze(std::mem::replace(words, empty));
        self.instruments.leave(start, &[]);
        shared
    }

    /// Closes the top-level `CrossFile` span and wraps shard answers with collected metadata.
    fn finish_spread_answers(
        &self,
        phase_start: I::Start,
        spread_result: Result<JobAnswers<<F::Store as Tables>::Answers>, CrossFileError>,
        dependencies: Vec<RequestDependencies>,
        unread: Vec<RequestUnread>,
    ) -> Result<CrossFileAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
        let rules = match spread_result {
            Ok(value) => Vec::from(value),
            Err(error) => {
                self.instruments.leave(phase_start, &[]);
                return Err(error);
            }
        };
        let rows_out: u64 = rules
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
        let count = MeasurementCount {
            name: CrossFileCount::RowsOut.into(),
            value: CountAmount::from(rows_out),
        };
        self.instruments.leave(phase_start, &[count]);
        Ok(CrossFileAnswers {
            rules,
            dependencies,
            unread: unread.into_boxed_slice(),
        })
    }
}

/// Optional union closed-population outcome for a coalesced request group.
type UnionOutcome<P> = Option<Result<ActivePopulation<P>, FileRefusal>>;

impl<Owner, H, O> CrossFileRunWriter<'_, Owner, H, O>
where
    H: HostTables,
    O: FileProject,
{
    /// Returns the base symbol dictionary prefix for joining handovers.
    fn base_prefix(&self) -> SeedPrefix<'_> {
        self.run.requests.first().map_or(SeedPrefix::Empty, |req| {
            SeedPrefix::Program(ProgramSymbolsView::from(req.programs).0)
        })
    }

    /// Allocates empty per-request collection accumulators sized for `self.run.requests`.
    fn empty_slots<P>(&self) -> CollectedRequestSlots<P>
    where
        P: Send + Sync + 'static,
    {
        let len = self.run.requests.len();
        CollectedRequestSlots {
            active_populations: Vec::new(),
            pop_slots: vec![ProjectPopulationSlot::None; len],
            dependencies_by_req: vec![None; len],
            unread_by_req: vec![None; len],
        }
    }

    /// Classifies whether a coalesced group should attempt a union closed-population collect.
    fn group_union_policy(
        &self,
        group: &CoalescedCollectionGroup,
        per_req_wanted: &[Vec<Relation>],
    ) -> UnionPolicy {
        let subsets = if group
            .members
            .iter()
            .any(|&idx| per_req_wanted.get(idx.0) != Some(&group.union_wanted))
        {
            WantedSubsets::Distinct
        } else {
            WantedSubsets::Shared
        };
        let has_unread = self
            .run
            .requests
            .get(group.representative.0)
            .is_some_and(|rep| {
                rep.inventory_files.iter().any(|file| {
                    matches!(
                        file,
                        RequestFile::Unread { .. } | RequestFile::Absent { .. }
                    )
                })
            });
        let attempt_union = if subsets == WantedSubsets::Distinct && has_unread {
            Presence::Absent
        } else {
            Presence::Present
        };
        UnionPolicy {
            subsets,
            attempt_union,
        }
    }

    /// Builds a [`ClosedCollectRequest`] for `idx` borrowing its inventory and wanted slice.
    fn closed_collect_req<'a, S>(
        &'a self,
        idx: RequestIndex,
        joined: &'a JoinedHandovers<S>,
        wanted: &'a [Relation],
    ) -> Option<ClosedCollectRequest<'a, S>>
    where
        S: Tables,
    {
        let req = self.run.requests.get(idx.0)?;
        Some(ClosedCollectRequest {
            inputs: &req.inputs,
            inventory_files: req.inventory_files,
            joined,
            wanted,
        })
    }

    /// Builds [`ShardData`] borrowing `self.run` alongside joined phase outputs.
    fn build_shard_data<'a, S>(
        &'a self,
        joined: &'a JoinedHandovers<S>,
        shared_words: &'a FrozenDictionary,
        active_populations: &'a [Arc<CollectedPopulation<S::Packed>>],
        groups: &'a [Vec<WorkEntry>],
    ) -> ShardData<'a, S, H, O>
    where
        S: Tables,
    {
        ShardData {
            run: &self.run,
            joined,
            shared_words,
            active_populations,
            groups,
        }
    }

    /// Groups requests sharing identical closed-project collection inputs into coalesced groups.
    fn build_coalesced_groups<S>(
        &self,
        per_req_wanted: &[Vec<Relation>],
        joined: &JoinedHandovers<S>,
    ) -> Vec<CoalescedCollectionGroup>
    where
        S: Tables,
    {
        let requests = self.run.requests;
        let mut groups: Vec<CoalescedCollectionGroup> = Vec::new();
        for (req_idx, (req, wanted)) in requests.iter().zip(per_req_wanted.iter()).enumerate() {
            if wanted.is_empty() {
                continue;
            }
            let digest = InventoryInputsDigest::from((&req.inputs, req.inventory_files, joined));
            let req_index = RequestIndex(req_idx);
            if let Some(group) = groups.iter_mut().find(|group| {
                requests.get(group.representative.0).is_some_and(|rep| {
                    same_collection_inputs(&rep.inputs, group.inputs_digest, &req.inputs, digest)
                        == InputMatch::Same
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
        }
        groups
    }

    /// Resolves whether a coalesced union outcome applies to the whole group or returns fallback members.
    fn classify_group_outcome<'g, P>(
        &self,
        union_outcome: UnionOutcome<P>,
        group: &'g CoalescedCollectionGroup,
        subsets: WantedSubsets,
        slots: &mut CollectedRequestSlots<P>,
    ) -> &'g [RequestIndex]
    where
        P: Send + Sync + 'static,
    {
        let requests = self.run.requests;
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

impl<S: Tables> Debug for Handover<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Handover))
            .field(stringify!(records), &self.records.len())
            .field(stringify!(paths), &self.paths.len())
            .field(stringify!(finalized), &self.finalized)
            .finish_non_exhaustive()
    }
}

impl<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I> CrossFileServicePort
    for CrossFileService<A, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>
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
    Spread: ShardSpreadServicePort<F::Store>,
    I: Instruments,
{
    type Population = Population::Population;
    type Store = F::Store;
    type Stores = F;
    type Instruments = I;
    type Dictionaries = D;
    type Project<'a, O>
        = CrossFileProjectReader<'a, Self, O>
    where
        Self: 'a,
        O: FileProject + 'a;
    type Session<'a, H, O>
        = CrossFileRunWriter<'a, Self, H, O>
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
        SeededHandover::from((
            TransferSeed(prefix, absent),
            vocabularies,
            &self.dictionaries,
        ))
        .0
    }

    /// Open the worker's per-file intake and borrow its handover until the sink drops.
    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a {
        self.workers.carry.file(handover)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.workers.carry.finalize_handover(handover);
    }
}

impl<A, F, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I, O: FileProject>
    ProjectSessionServicePort<Population::Population>
    for CrossFileProjectReader<
        '_,
        CrossFileService<A, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>,
        O,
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
    Spread: ShardSpreadServicePort<F::Store>,
    I: Instruments,
{
    fn project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_>,
    ) -> Population::Population {
        Population::Session::from((&self.owner.population, self.observe))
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
> CrossFileSessionServicePort<F::Store>
    for CrossFileRunWriter<
        '_,
        CrossFileService<A, Population, Transfer, Collect, Frame, Shard, Readers, D, Spread, I>,
        H,
        O,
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
    Spread: ShardSpreadServicePort<F::Store>,
    I: Instruments,
{
    fn cross_file(
        self,
        handed: Handovers<F::Store>,
        retained: &mut ClosedPopulations<<F::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
        let (owner, workers, kit) = (self.owner, &self.owner.workers, &self.owner.instruments);
        let phase_start = kit.enter(CrossFilePoint::CrossFile.into());
        let mut coord_store = workers.stores.worker(WorkerShare(Count::from(1_usize)));
        let Ok(mut joined) = Transfer::Join::from((&workers.carry, &mut coord_store))
            .join_handovers(handed, self.base_prefix())
        else {
            kit.leave(phase_start, &[]);
            return Err(CrossFileError::WorkersFailed);
        };
        let mut per_req_wanted = Vec::with_capacity(self.run.requests.len());
        for req in self.run.requests {
            let mut wanted = Vec::new();
            for rule in req.rules {
                wanted.extend(
                    workers
                        .framing
                        .project_relations_for_rule(req.programs, rule.rule)
                        .0,
                );
            }
            wanted.sort_unstable();
            wanted.dedup();
            per_req_wanted.push(wanted);
        }
        let mut slots = self.empty_slots();
        let mut collect_closed = |req: &ClosedCollectRequest<'_, F::Store>, obs: &O| {
            Collect::Session::<'_, F::Store, O>::from((
                &workers.project_collect,
                (&mut coord_store, obs),
            ))
            .ensure_closed_population(req, retained)
        };
        for mut group in self.build_coalesced_groups(&per_req_wanted, &joined) {
            group.union_wanted.sort_unstable();
            group.union_wanted.dedup();
            let policy = self.group_union_policy(&group, &per_req_wanted);
            let union_outcome = (policy.attempt_union == Presence::Present)
                .then(|| {
                    let req = self.closed_collect_req(
                        group.representative,
                        &joined,
                        &group.union_wanted,
                    )?;
                    let obs = self.run.requests.get(group.representative.0)?.observe;
                    Some(collect_closed(&req, obs))
                })
                .flatten();
            for &idx in
                self.classify_group_outcome(union_outcome, &group, policy.subsets, &mut slots)
            {
                if let (Some(wanted), Some(member_req)) =
                    (per_req_wanted.get(idx.0), self.run.requests.get(idx.0))
                    && let Some(req) = self.closed_collect_req(idx, &joined, wanted)
                {
                    let out = collect_closed(&req, member_req.observe);
                    record_fallback_outcome(&mut slots, idx, member_req.request, out);
                }
            }
        }
        drop(coord_store);
        let collected = finish_collected_requests(slots);
        (joined.notes, joined.manifests) = (FxHashMap::default(), FxHashMap::default());
        let work_plan = workers
            .framing
            .plan_work_groups(&self.run, &collected.pop_slots, &joined);
        let shared_words = owner.freeze_shared_words(&mut joined.words);
        let retention = Readers::Retention::from((
            &workers.last_reader,
            work_plan.tracker,
            std::mem::take(&mut joined.blocks),
            std::mem::take(&mut joined.frontiers),
        ));
        let spread_result = {
            let data = self.build_shard_data(
                &joined,
                &shared_words,
                &collected.active_populations,
                &work_plan.groups,
            );
            let runner = |ordinal, width| {
                Shard::Shard::from((&workers.evaluate, &data, &retention)).run_shard(ordinal, width)
            };
            let jobs = CrossFileJobs {
                group_count: Count::from(work_plan.groups.len()),
                registered_work: self.run.registered_work,
            };
            Spread::Session::from((&owner.spread, runner)).spread(jobs)
        };
        retention.release_all();
        drop((work_plan.groups, shared_words, joined));
        drop((collected.active_populations, collected.pop_slots));
        owner.finish_spread_answers(
            phase_start,
            spread_result,
            collected.dependencies,
            collected.unread,
        )
    }
}
