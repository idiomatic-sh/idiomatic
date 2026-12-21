// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive cross-file shard evaluation service pairing EvaluateService with its Shard/Work/Ready/Publish role writers in one module as required by role-construction-at-root.
//! Interleaved shard execution, per-request cross-file rule evaluation, repeat/node memo
//! seeding, and `AnswerTable::publish` driver.
use super::interface::{
    EvaluateServicePort, PublishServicePort, ReadyEntryServicePort, ShardServicePort,
    WorkEntryServicePort,
};
use super::schema::{ActiveProject, ReadPlan};
use super::types::{
    EvaluationServices, MemoAdmissionGate, PartialPresence, PublishRequest, ReadyEntryInput,
    RepeatSeeded,
};
use crate::answers::interface::{AnswersServicePort, AnswersSessionServicePort as _};
use crate::answers::types::{
    AbsentWord, AdmittedFiles, AnswerEmit, AnswerPlaces, AnswerWords, AnswerWordsIndex, NodeOrigin,
    PublishAnswers,
};
use crate::completeness::interface::{
    CompletenessServicePort, RestrictionServicePort, SessionServicePort as _,
};
use crate::completeness::types::CompletenessParts;
use crate::cross_file::concepts::framing::interface::{
    BoundFactsServicePort as _, FrameEntryServicePort as _, FramingServicePort,
};
use crate::cross_file::concepts::framing::types::{
    FrameEntryInput, FramedEval, GroupMemos, ShardData, ShardScratch, ShardTableCache, WorkEntry,
};
use crate::cross_file::concepts::joined::interface::JoinedServicePort;
use crate::cross_file::concepts::joined::types::{
    JoinedHandovers, PhaseInputs, PhaseResources, ShardPaths,
};
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::concepts::last_reader::types::RepeatEligibility;
use crate::cross_file::concepts::readiness::interface::{
    CandidateServicePort as _, ReadinessCheckServicePort as _, ReadinessServicePort,
};
use crate::cross_file::concepts::readiness::types::{
    LocateCache, ReadinessRequest, ReadinessVerdict,
};
use crate::cross_file::concepts::repeats::interface::{RepeatMemoServicePort, RepeatsServicePort};
use crate::cross_file::concepts::repeats::types::{
    EvaluatedMemo, MemoCandidate, NodeReuseCandidate, NodeReuseMemo, ReuseToggle,
};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFileAnswer, CrossFilePoint, ShardCount, ShardOrdinal};
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::rule_budget::interface::RuleBudgetServicePort;
use crate::rule_budget::types::BudgetCheck;
use crate::scan::constants::MSG_BINDING_OUT_OF_RANGE;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::RuleAnswer;
use crate::shard_spread::types::{JobAnswers, TaggedAnswer};
use crate::source_read::interface::SourceReadServicePort;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::author::types::SourcePath;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::{interface::RunServicePort, types::NodeTable};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_programs::load::types::ProgramAbsentWordView;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::tables::{interface::TablesServicePort as StoreFactory, types::WorkerShare};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;
use std::ops::Deref;

/// Builds a single `rows_out` count array for cross-file instrumentation.
fn rows_out(value: CountAmount) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: CrossFileCount::RowsOut.into(),
        value,
    }]
}

/// Identify the same binding as the file worker that handed it over.
fn rule_ordinal(entry: &WorkEntry) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: CrossFileCount::RuleOrdinal.into(),
        value: CountAmount::from(u64::try_from(usize::from(entry.binding.0)).unwrap_or(u64::MAX)),
    }]
}

/// Sub-service owning store factory, completeness runner, locator template, budget guard,
/// sub-services, and instrumentation for interleaved cross-file shard evaluation.
pub(super) struct EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D> {
    /// Shared selections across all workers.
    selection: EvaluationServices<F, G, V, M, Y>,
    /// Completeness and operator graph evaluation sub-service.
    completeness: CompletenessParts<R, P, A>,
    /// Template locator cloned per file on each shard.
    locate: L,
    /// Per-rule memory/work budget guard.
    budget: B,
    /// Measurement observer for cross-file execution and publication.
    instruments: I,
    /// Creates worker dictionaries from frozen words.
    dictionaries: D,
    /// Supplies the empty semantic tree for each cross-file phase.
    trees: T,
}

/// Shard evaluation pass bound to shared run data and last-reader handover retention.
pub(super) struct EvaluateShardWriter<'a, Owner, F: StoreFactory, H, O, HRet> {
    /// Owning evaluate service.
    owner: &'a Owner,
    /// Shared shard input data.
    data: &'a ShardData<'a, F::Store, H, O>,
    /// Handover retention tracker released after each reader finishes.
    retention: &'a HRet,
}

/// Single work-entry evaluation pass binding shard data, retention, and shard scratch.
pub(super) struct WorkEntryWriter<'a, 's, Owner, F: StoreFactory, H, O, L, I, W, HRet> {
    /// Owning evaluate service.
    owner: &'a Owner,
    /// Shared shard input data.
    data: &'a ShardData<'a, F::Store, H, O>,
    /// Handover retention tracker.
    retention: &'a HRet,
    /// Shard-local execution scratch.
    scratch: &'a mut ShardScratch<'s, F::Store, L, I, W>,
}

/// Validated ready-entry evaluation pass binding framed inputs, retention, and shard scratch.
pub(super) struct ReadyEntryWriter<'a, 's, Owner, F: StoreFactory, H, O, L, I, W, HRet> {
    /// Owning evaluate service.
    owner: &'a Owner,
    /// Validated ready-entry inputs.
    input: &'a ReadyEntryInput<'a, F::Store, H, O>,
    /// Handover retention tracker.
    retention: &'a HRet,
    /// Shard-local execution scratch.
    scratch: &'a mut ShardScratch<'s, F::Store, L, I, W>,
}

/// Emit candidate location, repeat memo admission, and answer table publication writer.
pub(super) struct PublishEmitWriter<'a, Owner, Q, O, L, I> {
    /// Owning evaluate service.
    owner: &'a Owner,
    /// Worker execution buffers holding materialized node tables.
    buffers: &'a mut Q,
    /// Live source reader for span location verification.
    observe: &'a O,
    /// Shard-local per-file tree locator cache.
    locate_cache: &'a mut LocateCache<L, I>,
}

impl<'a, Owner, F: StoreFactory, H, O, HRet> EvaluateShardWriter<'a, Owner, F, H, O, HRet> {
    /// Binds owning evaluate service, shared shard data, and handover retention.
    pub(super) const fn with(
        owner: &'a Owner,
        data: &'a ShardData<'a, F::Store, H, O>,
        retention: &'a HRet,
    ) -> Self {
        Self {
            owner,
            data,
            retention,
        }
    }
}

impl<'a, 's, Owner, F: StoreFactory, H, O, L, I, W, HRet>
    WorkEntryWriter<'a, 's, Owner, F, H, O, L, I, W, HRet>
{
    /// Binds owning evaluate service, shared shard data, handover retention, and scratch.
    pub(super) const fn with(
        owner: &'a Owner,
        data: &'a ShardData<'a, F::Store, H, O>,
        retention: &'a HRet,
        scratch: &'a mut ShardScratch<'s, F::Store, L, I, W>,
    ) -> Self {
        Self {
            owner,
            data,
            retention,
            scratch,
        }
    }
}

impl<'a, 's, Owner, F: StoreFactory, H, O, L, I, W, HRet>
    ReadyEntryWriter<'a, 's, Owner, F, H, O, L, I, W, HRet>
{
    /// Binds owning evaluate service, validated ready input, handover retention, and scratch.
    pub(super) const fn with(
        owner: &'a Owner,
        input: &'a ReadyEntryInput<'a, F::Store, H, O>,
        retention: &'a HRet,
        scratch: &'a mut ShardScratch<'s, F::Store, L, I, W>,
    ) -> Self {
        Self {
            owner,
            input,
            retention,
            scratch,
        }
    }
}

impl<'a, Owner, Q, O, L, I> PublishEmitWriter<'a, Owner, Q, O, L, I> {
    /// Binds owning evaluate service, worker buffers, source observer, and locator cache.
    pub(super) const fn with(
        owner: &'a Owner,
        buffers: &'a mut Q,
        observe: &'a O,
        locate_cache: &'a mut LocateCache<L, I>,
    ) -> Self {
        Self {
            owner,
            buffers,
            observe,
            locate_cache,
        }
    }
}

impl<'a, Owner, F: StoreFactory, H, O, HRet>
    From<(&'a Owner, &'a ShardData<'a, F::Store, H, O>, &'a HRet)>
    for EvaluateShardWriter<'a, Owner, F, H, O, HRet>
{
    fn from(
        (owner, data, retention): (&'a Owner, &'a ShardData<'a, F::Store, H, O>, &'a HRet),
    ) -> Self {
        Self::with(owner, data, retention)
    }
}

impl<'a, 's, Owner, F: StoreFactory, H, O, L, I, W, HRet>
    From<(
        &'a Owner,
        (
            &'a ShardData<'a, F::Store, H, O>,
            &'a HRet,
            &'a mut ShardScratch<'s, F::Store, L, I, W>,
        ),
    )> for WorkEntryWriter<'a, 's, Owner, F, H, O, L, I, W, HRet>
{
    fn from(
        (owner, (data, retention, scratch)): (
            &'a Owner,
            (
                &'a ShardData<'a, F::Store, H, O>,
                &'a HRet,
                &'a mut ShardScratch<'s, F::Store, L, I, W>,
            ),
        ),
    ) -> Self {
        Self::with(owner, data, retention, scratch)
    }
}

impl<'a, 's, Owner, F: StoreFactory, H, O, L, I, W, HRet>
    From<(
        &'a Owner,
        (
            &'a ReadyEntryInput<'a, F::Store, H, O>,
            &'a HRet,
            &'a mut ShardScratch<'s, F::Store, L, I, W>,
        ),
    )> for ReadyEntryWriter<'a, 's, Owner, F, H, O, L, I, W, HRet>
{
    fn from(
        (owner, (input, retention, scratch)): (
            &'a Owner,
            (
                &'a ReadyEntryInput<'a, F::Store, H, O>,
                &'a HRet,
                &'a mut ShardScratch<'s, F::Store, L, I, W>,
            ),
        ),
    ) -> Self {
        Self::with(owner, input, retention, scratch)
    }
}

impl<'a, Owner, Q, O, L, I> From<(&'a Owner, (&'a mut Q, &'a O, &'a mut LocateCache<L, I>))>
    for PublishEmitWriter<'a, Owner, Q, O, L, I>
{
    fn from(
        (owner, (buffers, observe, locate_cache)): (
            &'a Owner,
            (&'a mut Q, &'a O, &'a mut LocateCache<L, I>),
        ),
    ) -> Self {
        Self::with(owner, buffers, observe, locate_cache)
    }
}

impl<Y, F, G, V, M, R, P, A, L, B, I, T, D> EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D>
where
    F: StoreFactory,
    I: Instruments,
{
    /// Construct a shard evaluation policy.
    pub(super) fn new(
        selection: EvaluationServices<F, G, V, M, Y>,
        completeness: CompletenessParts<R, P, A>,
        locate: L,
        budget: B,
        instruments: I,
        dictionaries: D,
        trees: T,
    ) -> Self {
        Self {
            selection,
            completeness,
            locate,
            budget,
            instruments,
            dictionaries,
            trees,
        }
    }
}

impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D> EvaluateServicePort<F>
    for EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D>
where
    F: StoreFactory + Send + Sync,
    Y: AnswersServicePort + Send + Sync,
    G: FramingServicePort<I>,
    V: ReadinessServicePort,
    M: RepeatsServicePort,
    P: CompletenessServicePort + Send + Sync,
    C: OperatorCatalog,
    A: Deref<Target = C> + Send + Sync,
    R: Fn(F::Store) -> W + Send + Sync,
    W: RunServicePort<F::Store>,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: InternServicePort<Instruments = I>,
    T: TreesServicePort,
    I: Instruments + Clone,
{
    type Locate = L;
    type Kit = I;
    type Framing = G;
    type Readiness = V;
    type Repeats = M;
    type Completeness = P;
    type Operators = C;
    type Trees = T;
    type Dictionaries = D;
    fn framing(&self) -> &G {
        &self.selection.framing
    }
    fn readiness(&self) -> &V {
        &self.selection.readiness
    }
    fn repeats(&self) -> &M {
        &self.selection.repeats
    }
    fn classifier(&self) -> &P {
        &self.completeness.classifier
    }
    fn operators(&self) -> &C {
        &self.completeness.operators
    }
    fn trees(&self) -> &T {
        &self.trees
    }
    fn dictionaries(&self) -> &D {
        &self.dictionaries
    }
    fn open_scratch<'p>(
        &self,
        share: WorkerShare,
        joined: &'p JoinedHandovers<F::Store>,
        shared_words: &FrozenDictionary,
    ) -> ShardScratch<'p, F::Store, Self::Locate, Self::Kit, Self::Worker> {
        ShardScratch {
            buffers: (self.completeness.runner)(self.selection.stores.worker(share)),
            words: self.dictionaries.seeded(shared_words),
            paths: ShardPaths::borrowing(&joined.paths, &joined.path_ids),
            answer_words: AnswerWordsIndex::default(),
            locate_cache: LocateCache::new(
                self.locate.clone(),
                EvaluateServicePort::observer(self).clone(),
            ),
            table_cache: ShardTableCache::default(),
        }
    }
    fn check_budget(&self) -> Result<BudgetCheck, CrossFileError> {
        self.budget.check().map_err(CrossFileError::MemoryRead)
    }
    type Worker = W;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Shard<
        'a,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a,
    >
        = EvaluateShardWriter<'a, Self, F, H, O, HRet>
    where
        F::Store: 'a,
        Self: 'a;
    type Work<
        'a,
        's,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a,
    >
        = WorkEntryWriter<'a, 's, Self, F, H, O, L, I, W, HRet>
    where
        's: 'a,
        Self: 'a,
        F::Store: 'a,
        Self::Locate: 'a,
        Self::Worker: 'a;
    type Ready<
        'a,
        's,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a,
    >
        = ReadyEntryWriter<'a, 's, Self, F, H, O, L, I, W, HRet>
    where
        's: 'a,
        Self: 'a,
        F::Store: 'a,
        Self::Locate: 'a,
        Self::Worker: 'a;
    type Publish<'a, Q: RunServicePort<F::Store> + 'a, O: SourceReadServicePort + 'a>
        = PublishEmitWriter<'a, Self, Q, O, L, I>
    where
        Self::Locate: 'a,
        Self: 'a;
}

/// Step transition returning an updated writer alongside its step output.
struct EvalStep<Writer, Out> {
    /// Writer carried forward to the next step.
    next: Writer,
    /// Value produced alongside `next`.
    value: Out,
}

/// Result of probing repeat evaluation and node-reuse memos before plan execution.
enum PlanSeedOutcome {
    /// Emit node table was seeded directly from `memos.evaluated`.
    Reused,
    /// Full framed plan must execute; carries missed intermediate nodes to remember afterwards.
    Run(Vec<NodeReuseCandidate>),
}

impl<Owner, F, H, O, HRet> EvaluateShardWriter<'_, Owner, F, H, O, HRet>
where
    Owner: EvaluateServicePort<F>,
    F: StoreFactory + Send + Sync,
    H: HostTables,
    O: SourceReadServicePort,
    HRet: HandoverRetentionServicePort<F::Store>,
{
    /// Executes every interleaved group assigned to `ordinal` through `Owner::Work`.
    fn run_shard_with(
        self,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
        let owner = self.owner;
        let data = self.data;
        let retention = self.retention;
        let shard_idx = usize::try_from(u32::from(ordinal)).unwrap_or(0_usize);
        let step = usize::try_from(u32::from(width))
            .unwrap_or(1_usize)
            .max(1_usize);
        let mut answers = JobAnswers::default();
        let mut scratch = owner.open_scratch(
            WorkerShare(Count::from(step)),
            data.joined,
            data.shared_words,
        );
        let run_result =
            (|| -> Result<JobAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
                for group in data.groups.iter().skip(shard_idx).step_by(step) {
                    let mut memos = GroupMemos {
                        evaluated: EvaluatedMemo::default(),
                        reuse: NodeReuseMemo::from(Count::from(group.len())),
                    };
                    for entry in group {
                        let result = Owner::Work::from((owner, (data, retention, &mut scratch)))
                            .evaluate_work_entry(entry, &mut memos);
                        retention.release_after_reader(entry.order);
                        let answer = result?;
                        answers.entries.push(TaggedAnswer {
                            order: entry.order,
                            answer,
                        });
                    }
                }
                Ok(answers)
            })();
        <Owner::Framing as FramingServicePort<Owner::Kit>>::Facts::<'_, F::Store, _>::from((
            owner.framing(),
            (&mut scratch.buffers, &mut scratch.table_cache),
        ))
        .release_cached_tables();
        run_result
    }
}

impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D, H, O, HRet> ShardServicePort<F>
    for EvaluateShardWriter<
        '_,
        EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D>,
        F,
        H,
        O,
        HRet,
    >
where
    O: SourceReadServicePort,
    H: HostTables,
    HRet: HandoverRetentionServicePort<F::Store>,
    F: StoreFactory + Send + Sync,
    Y: AnswersServicePort + Send + Sync,
    G: FramingServicePort<I>,
    V: ReadinessServicePort,
    M: RepeatsServicePort,
    P: CompletenessServicePort + Send + Sync,
    C: OperatorCatalog,
    A: Deref<Target = C> + Send + Sync,
    R: Fn(F::Store) -> W + Send + Sync,
    W: RunServicePort<F::Store>,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: InternServicePort<Instruments = I>,
    T: TreesServicePort,
    I: Instruments + Clone,
{
    fn run_shard(
        self,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
        self.run_shard_with(ordinal, width)
    }
}

impl<Owner, F, H, O, HRet>
    WorkEntryWriter<'_, '_, Owner, F, H, O, Owner::Locate, Owner::Kit, Owner::Worker, HRet>
where
    Owner: EvaluateServicePort<F>,
    F: StoreFactory + Send + Sync,
    H: HostTables,
    O: SourceReadServicePort,
    HRet: HandoverRetentionServicePort<F::Store>,
{
    /// Evaluates one work entry via `Owner::Ready`, closing worker buffers on every exit.
    fn evaluate_work_entry_with(
        self,
        entry: &WorkEntry,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<CrossFileAnswer<<F::Store as Tables>::Answers>, CrossFileError> {
        let owner = self.owner;
        let data = self.data;
        let retention = self.retention;
        match owner.check_budget()? {
            BudgetCheck::Fits => {}
            BudgetCheck::Exceeds => {
                return Ok(CrossFileAnswer::from((entry, FileRefusal::OverBudget)));
            }
        }
        let (Some(req), Some(binding)) = (
            data.run.requests.get(entry.request_index.0),
            data.run.bindings.get(usize::from(entry.binding.0)),
        ) else {
            return Ok(CrossFileAnswer::from((
                entry,
                FileRefusal::Project(ProjectRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned())),
            )));
        };
        let population =
            match ActiveProject::try_from((data.active_populations, &entry.project_slot)) {
                Ok(ActiveProject(pop)) => pop,
                Err(refusal) => return Ok(CrossFileAnswer::from((entry, refusal))),
            };
        let ReadPlan(cut, coverage, cut_presence) =
            match ReadPlan::try_from((req.programs, entry.rule, binding.slice)) {
                Ok(found) => found,
                Err(refusal) => return Ok(CrossFileAnswer::from((entry, refusal))),
            };
        let inputs_start = owner.observer().enter(CrossFilePoint::JoinedInputs.into());
        let readiness =
            <Owner::Readiness as ReadinessServicePort>::Check::from((owner.readiness(), retention))
                .prepare_request_readiness(
                    &ReadinessRequest {
                        programs: req.programs,
                        rule: entry.rule,
                        coverage,
                        binding: entry.binding,
                        request: entry.request,
                        files: req.files,
                        inventory: req.inputs.inventory,
                        cut_presence,
                        population,
                        joined: data.joined,
                    },
                    &mut self.scratch.paths,
                );
        owner.observer().leave(inputs_start, &[]);
        let (partial, skipped, incomplete) = match readiness {
            Ok(ReadinessVerdict::Withheld { partial, skipped }) => {
                return Ok(CrossFileAnswer {
                    request: entry.request,
                    rule: entry.rule,
                    answer: RuleAnswer::Empty {
                        partial: Vec::new(),
                    },
                    skipped: skipped.into_boxed_slice(),
                    partial: partial.into_boxed_slice(),
                });
            }
            Ok(ReadinessVerdict::Ready {
                partial,
                skipped,
                incomplete,
            }) => (partial, skipped, incomplete),
            Err(refusal) => return Ok(CrossFileAnswer::from((entry, refusal))),
        };
        let partial_presence = if partial.is_empty() {
            PartialPresence::Clean
        } else {
            PartialPresence::HasPartials
        };
        let ready_input = ReadyEntryInput {
            joined: data.joined,
            entry,
            req,
            binding,
            cut,
            population,
            skipped: &skipped,
            incomplete: &incomplete,
            partial_presence,
        };
        let ready = Owner::Ready::from((owner, (&ready_input, retention, &mut *self.scratch)));
        let eval_result = owner.observer().measure_leaf_with_counts(
            CrossFilePoint::EvaluateBinding.into(),
            &rule_ordinal(entry),
            || ready.evaluate_ready_entry(memos),
        );
        self.scratch.buffers.request_ended();
        self.scratch.buffers.ended();
        let answer = eval_result.unwrap_or_else(RuleAnswer::Refused);
        Ok(CrossFileAnswer {
            request: entry.request,
            rule: entry.rule,
            answer,
            skipped: skipped.into_boxed_slice(),
            partial: partial.into_boxed_slice(),
        })
    }
}

impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D, H, O, HRet> WorkEntryServicePort<F>
    for WorkEntryWriter<
        '_,
        '_,
        EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D>,
        F,
        H,
        O,
        L,
        I,
        W,
        HRet,
    >
where
    O: SourceReadServicePort,
    H: HostTables,
    HRet: HandoverRetentionServicePort<F::Store>,
    F: StoreFactory + Send + Sync,
    Y: AnswersServicePort + Send + Sync,
    G: FramingServicePort<I>,
    V: ReadinessServicePort,
    M: RepeatsServicePort,
    P: CompletenessServicePort + Send + Sync,
    C: OperatorCatalog,
    A: Deref<Target = C> + Send + Sync,
    R: Fn(F::Store) -> W + Send + Sync,
    W: RunServicePort<F::Store>,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: InternServicePort<Instruments = I>,
    T: TreesServicePort,
    I: Instruments + Clone,
{
    fn evaluate_work_entry(
        self,
        entry: &WorkEntry,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<CrossFileAnswer<<F::Store as Tables>::Answers>, CrossFileError> {
        self.evaluate_work_entry_with(entry, memos)
    }
}

impl<Owner, F, H, O, HRet>
    ReadyEntryWriter<'_, '_, Owner, F, H, O, Owner::Locate, Owner::Kit, Owner::Worker, HRet>
where
    Owner: EvaluateServicePort<F>,
    O: SourceReadServicePort,
    H: HostTables,
    HRet: HandoverRetentionServicePort<F::Store>,
    F: StoreFactory + Send + Sync,
{
    /// Probes `memos.evaluated` and `memos.reuse`, seeding hits into `scratch.buffers`.
    fn try_reuse_or_seed_nodes(
        self,
        framed: &FramedEval<'_, F::Store>,
        reusable: MemoAdmissionGate,
        memos: &mut GroupMemos<F::Store>,
    ) -> EvalStep<Self, PlanSeedOutcome> {
        let owner = self.owner;
        let input = self.input;
        if reusable == MemoAdmissionGate::Offer {
            let prior_start = owner.observer().enter(CrossFilePoint::RepeatsPrior.into());
            let hit = RepeatMemoServicePort::find_evaluated(
                &<Owner::Repeats as RepeatsServicePort>::Session::<'_, F::Store, _>::from((
                    owner.repeats(),
                    &self.scratch.buffers,
                )),
                &mut memos.evaluated,
                input.entry.scope,
                &framed.carried_for_memo,
                &framed.project_for_memo,
                &framed.hosted_for_memo,
            );
            owner.observer().leave(
                prior_start,
                &rows_out(CountAmount::from(u64::from(hit.is_ok()))),
            );
            if let Ok(cached_table) = hit {
                self.scratch.buffers.seed(framed.emit.node, cached_table);
                return EvalStep {
                    next: self,
                    value: PlanSeedOutcome::Reused,
                };
            }
        }
        if memos.reuse.toggle != ReuseToggle::Enabled || reusable != MemoAdmissionGate::Offer {
            return EvalStep {
                next: self,
                value: PlanSeedOutcome::Run(Vec::new()),
            };
        }
        let reuse_candidates = RepeatsServicePort::compute_reusable_nodes(
            owner.repeats(),
            input.req.programs,
            input.entry.rule,
            framed.plan,
            framed.emit.node,
            &framed.carried_nodes,
        );
        let mut missed_nodes = Vec::new();
        for &candidate in &reuse_candidates.0 {
            let lookup = RepeatMemoServicePort::reuse_get(
                &<Owner::Repeats as RepeatsServicePort>::Session::<'_, F::Store, _>::from((
                    owner.repeats(),
                    &self.scratch.buffers,
                )),
                &memos.reuse,
                candidate.node,
                candidate.deps,
                input.entry.scope,
                &framed.hosted_for_memo,
            );
            if let Ok(cached) = lookup {
                let hit_tok = owner
                    .observer()
                    .enter(CrossFilePoint::EvaluateMemoHit.into());
                self.scratch.buffers.seed(candidate.node, cached);
                owner.observer().leave(hit_tok, &[]);
            } else {
                let miss_tok = owner
                    .observer()
                    .enter(CrossFilePoint::EvaluateMemoMiss.into());
                missed_nodes.push(candidate);
                owner.observer().leave(miss_tok, &[]);
            }
        }
        EvalStep {
            next: self,
            value: PlanSeedOutcome::Run(missed_nodes),
        }
    }

    /// Executes the framed operator plan after restricting uncertain nodes and remembers missed reuse nodes.
    fn run_framed_plan(
        self,
        framed: &FramedEval<'_, F::Store>,
        missed_nodes: &[NodeReuseCandidate],
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<Self, FileRefusal> {
        let this = self;
        let owner = this.owner;
        let input = this.input;
        let frame_start = owner.observer().enter(CrossFilePoint::EvaluateFrame.into());
        let empty_tree = FileColumns::default();
        let mut admitted_cells = Vec::with_capacity(framed.admitted_files.len());
        for &id in &framed.admitted_files {
            admitted_cells.push(CellWord::from(u64::from(u32::from(id))));
        }
        let joined = FramingServicePort::joined(owner.framing());
        {
            let mut phase_inputs =
                <<Owner::Framing as FramingServicePort<Owner::Kit>>::Joined as JoinedServicePort>::Inputs::<'_, F::Store, _>::from((
                    joined,
                    PhaseInputs {
                        admitted: &admitted_cells,
                        facts: &framed.facts,
                        hosted: &framed.hosted,
                        frontiers: &framed.frontiers,
                        empty_tree: &empty_tree,
                        reader: owner.trees().lookup(),
                    },
                ));
            let mut phase_resources = <<Owner::Framing as FramingServicePort<Owner::Kit>>::Joined as JoinedServicePort>::Resources::from((
                joined,
                PhaseResources {
                    dictionaries: owner.dictionaries(),
                    symbols: &mut this.scratch.words,
                    base_paths: this.scratch.paths.base_paths,
                    extra_paths: &this.scratch.paths.extra_paths,
                    absent: ProgramAbsentWordView::from(input.req.programs).0,
                },
            ));
            let mut restricted = <Owner::Completeness as CompletenessServicePort>::Restriction::<
                '_,
                F::Store,
                _,
                _,
                _,
                _,
            >::from((
                owner.classifier(),
                &mut this.scratch.buffers,
                owner.operators(),
                &mut phase_inputs,
                &mut phase_resources,
            ));
            let restrict_result = RestrictionServicePort::restrict_uncertain(
                &mut restricted,
                framed.plan,
                framed.emit.node,
                input.incomplete,
            )
            .map_err(FileRefusal::Operator);
            owner.observer().leave(frame_start, &[]);
            restrict_result?;
            restricted
                .session()
                .run(framed.plan, framed.emit.node)
                .map_err(FileRefusal::Operator)?;
        }
        RepeatMemoServicePort::reuse_remember(
            &<Owner::Repeats as RepeatsServicePort>::Session::<'_, F::Store, _>::from((
                owner.repeats(),
                &this.scratch.buffers,
            )),
            &mut memos.reuse,
            missed_nodes,
            input.entry.scope,
            &framed.hosted_for_memo,
        );
        Ok(this)
    }

    /// Publishes the evaluated answer through [`EvaluateServicePort::Publish`].
    fn publish_answer_step(
        self,
        framed: &FramedEval<'_, F::Store>,
        admit_memo: MemoAdmissionGate,
        evaluated: &mut EvaluatedMemo<F::Store>,
    ) -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal> {
        let mut publish_req = PublishRequest {
            plan: framed.plan,
            emit: &framed.emit,
            rows: self.input.entry.rows,
            admitted_files: &framed.admitted_files,
            absent_word: AbsentWord::Known(ProgramAbsentWordView::from(self.input.req.programs).0),
            admit_memo,
            scope: self.input.entry.scope,
            carried_for_memo: &framed.carried_for_memo,
            project_for_memo: &framed.project_for_memo,
            hosted_for_memo: &framed.hosted_for_memo,
            paths: &self.scratch.paths,
            file_sources: &framed.file_sources,
            words: &self.scratch.words,
            answer_words: &mut self.scratch.answer_words,
        };
        Owner::Publish::from((
            self.owner,
            (
                &mut self.scratch.buffers,
                self.input.req.observe,
                &mut self.scratch.locate_cache,
            ),
        ))
        .publish_emit_answer(&mut publish_req, evaluated)
    }
}

impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D, H, O, HRet> ReadyEntryServicePort<F>
    for ReadyEntryWriter<
        '_,
        '_,
        EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D>,
        F,
        H,
        O,
        L,
        I,
        W,
        HRet,
    >
where
    O: SourceReadServicePort,
    H: HostTables,
    HRet: HandoverRetentionServicePort<F::Store>,
    F: StoreFactory + Send + Sync,
    Y: AnswersServicePort + Send + Sync,
    G: FramingServicePort<I>,
    V: ReadinessServicePort,
    M: RepeatsServicePort,
    P: CompletenessServicePort + Send + Sync,
    C: OperatorCatalog,
    A: Deref<Target = C> + Send + Sync,
    R: Fn(F::Store) -> W + Send + Sync,
    W: RunServicePort<F::Store>,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: InternServicePort<Instruments = I>,
    T: TreesServicePort,
    I: Instruments + Clone,
{
    /// Core evaluation of a ready entry; `evaluate_work_entry` ensures `request_ended` runs on all exits.
    fn evaluate_ready_entry(
        mut self,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal> {
        let owner = self.owner;
        let input = self.input;
        let retention = self.retention;
        let prog_start =
            EvaluateServicePort::observer(owner).enter(CrossFilePoint::EvaluateProgram.into());
        let outcome = (|| -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal> {
            let framed = G::Frame::<'_, '_, '_, F::Store, _, _, _, _, _>::from((
                &owner.selection.framing,
                (
                    &mut *self.scratch,
                    &FrameEntryInput {
                        joined: input.joined,
                        entry: input.entry,
                        req: input.req,
                        binding: input.binding,
                        cut: input.cut,
                        population: input.population,
                        skipped: input.skipped,
                        incomplete: input.incomplete,
                    },
                    retention,
                ),
            ))
            .frame_ready_entry()?;
            let can_reuse = input.entry.repeat == RepeatEligibility::Repeated
                && input.partial_presence == PartialPresence::Clean
                && input.incomplete.is_empty()
                && input.skipped.is_empty();
            let reusable = if can_reuse {
                MemoAdmissionGate::Offer
            } else {
                MemoAdmissionGate::Skip
            };
            let EvalStep {
                next,
                value: seed_outcome,
            } = self.try_reuse_or_seed_nodes(&framed, reusable, memos);
            self = next;
            let seeded = match seed_outcome {
                PlanSeedOutcome::Reused => RepeatSeeded::Reused,
                PlanSeedOutcome::Run(missed_nodes) => {
                    self = self.run_framed_plan(&framed, &missed_nodes, memos)?;
                    RepeatSeeded::Fresh
                }
            };
            let admit_memo = if can_reuse && seeded == RepeatSeeded::Fresh {
                MemoAdmissionGate::Offer
            } else {
                MemoAdmissionGate::Skip
            };
            self.publish_answer_step(&framed, admit_memo, &mut memos.evaluated)
        })();
        let out_rows = match &outcome {
            Ok(RuleAnswer::Rows { rows, .. }) => {
                u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
            }
            Ok(RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected)
            | Err(_) => 0_u64,
        };
        EvaluateServicePort::observer(owner)
            .leave(prog_start, &rows_out(CountAmount::from(out_rows)));
        outcome
    }
}

impl<Y, F, G, V, M, R, P, A, L, B, I, T, D, Q, O> PublishServicePort<F>
    for PublishEmitWriter<'_, EvaluateService<Y, F, G, V, M, R, P, A, L, B, I, T, D>, Q, O, L, I>
where
    O: SourceReadServicePort,
    Q: RunServicePort<F::Store>,
    F: StoreFactory,
    Y: AnswersServicePort,
    V: ReadinessServicePort,
    M: RepeatsServicePort,
    L: Locate + Clone,
    I: Instruments,
{
    fn publish_emit_answer(
        self,
        req: &mut PublishRequest<'_, F::Store>,
        evaluated_memo: &mut EvaluatedMemo<F::Store>,
    ) -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal> {
        let owner = self.owner;
        let buffers = self.buffers;
        let observe = self.observe;
        let locate_cache = self.locate_cache;
        let publish_start = owner
            .instruments
            .enter(CrossFilePoint::EvaluatePublish.into());
        let shape = PreparedNode::from((req.plan, req.emit.node)).shape;
        let published_result =
            (|| -> Result<Option<<F::Store as Tables>::Answers>, FileRefusal> {
                let NodeTable::Materialized(table) = buffers.table(req.emit.node) else {
                    return Ok(None);
                };

                let places = V::Candidates::<'_, F::Store, _, _, _>::from((
                    &owner.selection.readiness,
                    (buffers.as_ref(), observe),
                    locate_cache,
                ))
                .locate_emit_candidates(
                    &table,
                    shape,
                    req.emit,
                    req.file_sources,
                )?;
                if req.admit_memo == MemoAdmissionGate::Offer {
                    let _admitted =
                        M::Session::<'_, F::Store, _>::from((&owner.selection.repeats, &*buffers))
                            .admit_evaluation(
                                evaluated_memo,
                                &MemoCandidate {
                                    scope: req.scope,
                                    inputs: req.carried_for_memo,
                                    project: req.project_for_memo,
                                    hosted: req.hosted_for_memo,
                                    output: &table,
                                    answer_rows: Count::from(places.0.len()),
                                },
                            );
                }

                let source_paths: Vec<SourcePath<'_>> = req
                    .paths
                    .into_iter()
                    .map(|path| SourcePath::from(path.as_ref()))
                    .collect();
                let published = Y::Session::<'_, F::Store, _, _>::from((
                    &owner.selection.answers,
                    buffers,
                    req.words,
                ))
                .publish(PublishAnswers {
                    words: req.answer_words,
                    plan: req.plan,
                    emit: AnswerEmit {
                        bound: req.emit,
                        rows: req.rows,
                        admitted: AdmittedFiles::Listed(req.admitted_files),
                        origin: NodeOrigin::InCell,
                    },
                    absent: req.absent_word,
                    paths: &source_paths,
                    places: AnswerPlaces::Indexed(&places.0),
                })?;
                Ok(Some(published))
            })();
        let out_rows = match &published_result {
            Ok(Some(published)) => usize::from(published.rows()),
            Ok(None) | Err(_) => 0_usize,
        };
        owner.instruments.leave(
            publish_start,
            &rows_out(CountAmount::from(
                u64::try_from(out_rows).unwrap_or(u64::MAX),
            )),
        );
        let Some(published) = published_result? else {
            return Ok(RuleAnswer::Empty {
                partial: Vec::new(),
            });
        };

        if out_rows == 0_usize {
            Ok(RuleAnswer::Empty {
                partial: Vec::new(),
            })
        } else {
            Ok(RuleAnswer::Rows {
                rows: published,
                words: AnswerWords::from(&*req.answer_words),
                partial: Vec::new(),
            })
        }
    }
}
