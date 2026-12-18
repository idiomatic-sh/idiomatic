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
use crate::answers::types::AbsentWord;
use crate::answers::types::{
    AdmittedFiles, AnswerEmit, AnswerPlaces, AnswerWords, AnswerWordsIndex, NodeOrigin,
    PublishAnswers,
};
use crate::completeness::interface::{
    CompletenessServicePort, RestrictionServicePort as _, SessionServicePort as _,
};
use crate::completeness::types::CompletenessParts;
use crate::cross_file::concepts::framing::interface::{
    BoundFactsServicePort as _, FrameEntryServicePort as _, FramingServicePort,
};
use crate::cross_file::concepts::framing::types::{
    FrameEntryInput, FramedEval, GroupMemos, ShardData, ShardScratch, ShardTableCache, WorkEntry,
};
use crate::cross_file::concepts::joined::interface::JoinedServicePort;
use crate::cross_file::concepts::joined::types::{PhaseInputs, PhaseResources, ShardPaths};
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::concepts::last_reader::types::RepeatEligibility;
use crate::cross_file::concepts::readiness::interface::{
    CandidateServicePort as _, ReadinessCheckServicePort as _, ReadinessServicePort,
};
use crate::cross_file::concepts::readiness::types::{
    LocateCache, ReadinessRequest, ReadinessVerdict,
};
use crate::cross_file::concepts::repeats::interface::{
    RepeatMemoServicePort as _, RepeatsServicePort,
};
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
use crate::source_read::interface::SourceReadServicePort;
use crate::spread::types::{JobAnswers, TaggedAnswer};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::author::types::SourcePath;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::{interface::RunServicePort, types::NodeTable};
use ryo_programs::load::types::ProgramAbsentWordView;
use ryo_symbols::intern::interface::InternServicePort;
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

/// A selected shard policy or a worker session.
pub(super) struct EvaluateService<P, B> {
    /// Selected worker policies or the parent service.
    policy: P,
    /// Recorder or borrowed execution state.
    binding: B,
}
impl<P, B> From<(P, B)> for EvaluateService<P, B> {
    fn from((policy, binding): (P, B)) -> Self {
        Self { policy, binding }
    }
}
/// Sub-service owning store factory, completeness runner, locator template, budget guard,
/// sub-services, and instrumentation for interleaved cross-file shard evaluation.
pub(super) struct SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D> {
    /// Shared selections across all workers.
    selection: EvaluationServices<F, G, V, M, Y>,
    /// Completeness and operator graph evaluation sub-service.
    completeness: CompletenessParts<R, P, A>,
    /// Template locator cloned per file on each shard.
    locate: L,
    /// Per-rule memory/work budget guard.
    budget: B,
    /// Creates worker dictionaries from frozen words.
    dictionaries: D,
    /// Supplies the empty semantic tree for each cross-file phase.
    trees: T,
}
impl<Y, F, G, V, M, R, P, A, L, B, I, T, D>
    EvaluateService<SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D>, I>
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
            policy: SelectedPolicies {
                selection,
                completeness,
                locate,
                budget,
                dictionaries,
                trees,
            },
            binding: instruments,
        }
    }
}
impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D> EvaluateServicePort<F>
    for EvaluateService<SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D>, I>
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
    type Worker = W;
    fn observer(&self) -> &I {
        &self.binding
    }
    type Shard<
        'a,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a,
    >
        = EvaluateService<&'a Self, (&'a ShardData<'a, F::Store, H, O>, &'a HRet)>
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
        = EvaluateService<
        &'a Self,
        (
            &'a ShardData<'a, F::Store, H, O>,
            &'a HRet,
            &'a mut ShardScratch<'s, F::Store, L, I, W>,
        ),
    >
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
        = EvaluateService<
        &'a Self,
        (
            &'a ReadyEntryInput<'a, F::Store, H, O>,
            &'a HRet,
            &'a mut ShardScratch<'s, F::Store, L, I, W>,
        ),
    >
    where
        's: 'a,
        Self: 'a,
        F::Store: 'a,
        Self::Locate: 'a,
        Self::Worker: 'a;
    type Publish<'a, Q: RunServicePort<F::Store> + 'a, O: SourceReadServicePort + 'a>
        = EvaluateService<&'a Self, (&'a mut Q, &'a O, &'a mut LocateCache<L, I>)>
    where
        Self::Locate: 'a,
        Self: 'a;
}
impl<'a, Policy, Data, HRet> From<(&'a Policy, Data, HRet)>
    for EvaluateService<&'a Policy, (Data, HRet)>
{
    fn from((policy, data, retention): (&'a Policy, Data, HRet)) -> Self {
        Self {
            policy,
            binding: (data, retention),
        }
    }
}

impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D, H, O, HRet> ShardServicePort<F>
    for EvaluateService<
        &EvaluateService<SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D>, I>,
        (&ShardData<'_, F::Store, H, O>, &HRet),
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
        let service = self.policy;
        let resources = &service.policy;
        let (data, retention) = self.binding;
        let shard_idx = usize::try_from(u32::from(ordinal)).unwrap_or(0_usize);
        let step = usize::try_from(u32::from(width))
            .unwrap_or(1_usize)
            .max(1_usize);

        let mut answers = JobAnswers::default();
        let mut scratch = ShardScratch {
            buffers: (resources.completeness.runner)(
                resources
                    .selection
                    .stores
                    .worker(WorkerShare(Count::from(step))),
            ),
            words: resources.dictionaries.seeded(data.shared_words),
            paths: ShardPaths::borrowing(&data.joined.paths, &data.joined.path_ids),
            answer_words: AnswerWordsIndex::default(),
            locate_cache: LocateCache::new(
                resources.locate.clone(),
                EvaluateServicePort::observer(service).clone(),
            ),
            table_cache: ShardTableCache::default(),
        };

        let run_result =
            (|| -> Result<JobAnswers<<F::Store as Tables>::Answers>, CrossFileError> {
                for group in data.groups.iter().skip(shard_idx).step_by(step) {
                    let mut memos = GroupMemos {
                        evaluated: EvaluatedMemo::default(),
                        reuse: NodeReuseMemo::from(Count::from(group.len())),
                    };
                    for entry in group {
                        let result = <EvaluateService<_, _> as EvaluateServicePort<F>>::Work::from(
                            (service, (data, retention, &mut scratch)),
                        )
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
        G::Facts::<'_, F::Store, _>::from((
            &service.policy.selection.framing,
            (&mut scratch.buffers, &mut scratch.table_cache),
        ))
        .release_cached_tables();
        run_result
    }
}
impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D, H, O, HRet> WorkEntryServicePort<F>
    for EvaluateService<
        &EvaluateService<SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D>, I>,
        (
            &ShardData<'_, F::Store, H, O>,
            &HRet,
            &mut ShardScratch<'_, F::Store, L, I, W>,
        ),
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
    /// Evaluates one work entry inside a shard, always calling `request_ended` on every exit.
    fn evaluate_work_entry(
        self,
        entry: &WorkEntry,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<CrossFileAnswer<<F::Store as Tables>::Answers>, CrossFileError> {
        let service = self.policy;
        let (data, retention, scratch) = self.binding;
        match service.policy.budget.check() {
            Ok(BudgetCheck::Fits) => {}
            Ok(BudgetCheck::Exceeds) => {
                return Ok(CrossFileAnswer::from((entry, FileRefusal::OverBudget)));
            }
            Err(msg) => return Err(CrossFileError::MemoryRead(msg)),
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
        let inputs_start =
            EvaluateServicePort::observer(service).enter(CrossFilePoint::JoinedInputs.into());
        let readiness = V::Check::from((&service.policy.selection.readiness, retention))
            .prepare_request_readiness(&ReadinessRequest {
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
            });
        EvaluateServicePort::observer(service).leave(inputs_start, &[]);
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
        let eval_result = <EvaluateService<_, _> as EvaluateServicePort<F>>::Ready::from((
            service,
            (&ready_input, retention, &mut *scratch),
        ))
        .evaluate_ready_entry(memos);
        scratch.buffers.request_ended();
        scratch.buffers.ended();

        let answer = match eval_result {
            Ok(rule_answer) => rule_answer,
            Err(refusal) => RuleAnswer::Refused(refusal),
        };
        Ok(CrossFileAnswer {
            request: entry.request,
            rule: entry.rule,
            answer,
            skipped: skipped.into_boxed_slice(),
            partial: partial.into_boxed_slice(),
        })
    }
}
impl<Y, F, G, V, M, R, W, P, C, A, L, B, I, T, D, H, O, HRet> ReadyEntryServicePort<F>
    for EvaluateService<
        &EvaluateService<SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D>, I>,
        (
            &ReadyEntryInput<'_, F::Store, H, O>,
            &HRet,
            &mut ShardScratch<'_, F::Store, L, I, W>,
        ),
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
        self,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal> {
        let (service, (input, retention, scratch)) = (self.policy, self.binding);
        let prog_start =
            EvaluateServicePort::observer(service).enter(CrossFilePoint::EvaluateProgram.into());
        let outcome = (|| -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal> {
            let frame_input = FrameEntryInput {
                joined: input.joined,
                entry: input.entry,
                req: input.req,
                binding: input.binding,
                cut: input.cut,
                population: input.population,
                skipped: input.skipped,
                incomplete: input.incomplete,
            };
            let framed = G::Frame::<'_, '_, '_, F::Store, _, _, _, _, _>::from((
                &service.policy.selection.framing,
                (&mut *scratch, &frame_input, retention),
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
            let seeded = EvaluateService::from((service, (input, retention, &mut *scratch)))
                .execute_or_reuse_plan(&framed, reusable, memos)?;
            let admit_memo = if can_reuse && seeded == RepeatSeeded::Fresh {
                MemoAdmissionGate::Offer
            } else {
                MemoAdmissionGate::Skip
            };
            let mut publish_req = PublishRequest {
                plan: framed.plan,
                emit: &framed.emit,
                rows: input.entry.rows,
                admitted_files: &framed.admitted_files,
                absent_word: AbsentWord::Known(ProgramAbsentWordView::from(input.req.programs).0),
                admit_memo,
                scope: input.entry.scope,
                carried_for_memo: &framed.carried_for_memo,
                project_for_memo: &framed.project_for_memo,
                hosted_for_memo: &framed.hosted_for_memo,
                paths: &scratch.paths,
                file_sources: &framed.file_sources,
                words: &scratch.words,
                answer_words: &mut scratch.answer_words,
            };
            EvaluateService::from((
                service,
                (
                    &mut scratch.buffers,
                    input.req.observe,
                    &mut scratch.locate_cache,
                ),
            ))
            .publish_emit_answer(&mut publish_req, &mut memos.evaluated)
        })();
        let out_rows = match &outcome {
            Ok(RuleAnswer::Rows { rows, .. }) => {
                u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
            }
            Ok(RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected)
            | Err(_) => 0_u64,
        };
        EvaluateServicePort::observer(service)
            .leave(prog_start, &rows_out(CountAmount::from(out_rows)));
        outcome
    }
    /// Probes `memos.reuse` for reusable intermediate nodes, seeding hits into `scratch.buffers`
    /// and returning missed candidates for post-run retention.
    fn seed_reusable_nodes(
        self,
        framed: &FramedEval<'_, F::Store>,
        reusable: MemoAdmissionGate,
        memos: &mut GroupMemos<F::Store>,
    ) -> Vec<NodeReuseCandidate> {
        let (service, (input, _retention, scratch)) = (self.policy, self.binding);
        if memos.reuse.toggle != ReuseToggle::Enabled || reusable != MemoAdmissionGate::Offer {
            return Vec::new();
        }
        let reuse_candidates = service.policy.selection.repeats.compute_reusable_nodes(
            input.req.programs,
            input.entry.rule,
            framed.plan,
            framed.emit.node,
            &framed.carried_nodes,
        );
        let mut missed_nodes = Vec::new();
        for &candidate in &reuse_candidates {
            let lookup = M::Session::<'_, F::Store, _>::from((
                &service.policy.selection.repeats,
                &scratch.buffers,
            ))
            .reuse_get(
                &memos.reuse,
                candidate.node,
                candidate.deps,
                input.entry.scope,
                &framed.hosted_for_memo,
            );
            if let Ok(cached) = lookup {
                let hit_tok = EvaluateServicePort::observer(service)
                    .enter(CrossFilePoint::EvaluateMemoHit.into());
                scratch.buffers.seed(candidate.node, cached);
                EvaluateServicePort::observer(service).leave(hit_tok, &[]);
            } else {
                let miss_tok = EvaluateServicePort::observer(service)
                    .enter(CrossFilePoint::EvaluateMemoMiss.into());
                missed_nodes.push(candidate);
                EvaluateServicePort::observer(service).leave(miss_tok, &[]);
            }
        }
        missed_nodes
    }
    /// Runs the operator plan (or seeds from repeat/node memos) for a framed entry.
    fn execute_or_reuse_plan(
        self,
        framed: &FramedEval<'_, F::Store>,
        reusable: MemoAdmissionGate,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<RepeatSeeded, FileRefusal> {
        let (service, (input, retention, scratch)) = (self.policy, self.binding);
        if reusable == MemoAdmissionGate::Offer {
            let prior_start =
                EvaluateServicePort::observer(service).enter(CrossFilePoint::RepeatsPrior.into());
            let hit = M::Session::<'_, F::Store, _>::from((
                &service.policy.selection.repeats,
                &scratch.buffers,
            ))
            .find_evaluated(
                &mut memos.evaluated,
                input.entry.scope,
                &framed.carried_for_memo,
                &framed.project_for_memo,
                &framed.hosted_for_memo,
            );
            EvaluateServicePort::observer(service).leave(
                prior_start,
                &rows_out(CountAmount::from(u64::from(hit.is_ok()))),
            );
            if let Ok(cached_table) = hit {
                scratch.buffers.seed(framed.emit.node, cached_table);
                return Ok(RepeatSeeded::Reused);
            }
        }

        let missed_nodes = EvaluateService::from((service, (input, retention, &mut *scratch)))
            .seed_reusable_nodes(framed, reusable, memos);

        let frame_start =
            EvaluateServicePort::observer(service).enter(CrossFilePoint::EvaluateFrame.into());
        let empty_tree = FileColumns::default();
        let mut admitted_cells = Vec::with_capacity(framed.admitted_files.len());
        for &id in &framed.admitted_files {
            admitted_cells.push(CellWord::from(u64::from(u32::from(id))));
        }
        let mut phase_inputs =
            <G::Joined as JoinedServicePort>::Inputs::<'_, F::Store, _>::from(PhaseInputs {
                admitted: &admitted_cells,
                facts: &framed.facts,
                hosted: &framed.hosted,
                frontiers: &framed.frontiers,
                empty_tree: &empty_tree,
                reader: service.policy.trees.lookup(),
            });
        let mut phase_resources =
            <G::Joined as JoinedServicePort>::Resources::from(PhaseResources {
                dictionaries: &service.policy.dictionaries,
                symbols: &mut scratch.words,
                base_paths: scratch.paths.base_paths,
                extra_paths: &scratch.paths.extra_paths,
                absent: ProgramAbsentWordView::from(input.req.programs).0,
            });
        {
            let mut restricted = P::Restriction::<'_, F::Store, _, _, _, _>::from((
                &service.policy.completeness.classifier,
                &mut scratch.buffers,
                &*service.policy.completeness.operators,
                &mut phase_inputs,
                &mut phase_resources,
            ));
            let restrict_result = restricted
                .restrict_uncertain(framed.plan, framed.emit.node, input.incomplete)
                .map_err(FileRefusal::Operator);
            EvaluateServicePort::observer(service).leave(frame_start, &[]);
            restrict_result?;
            restricted
                .session()
                .run(framed.plan, framed.emit.node)
                .map_err(FileRefusal::Operator)?;
        }

        M::Session::<'_, F::Store, _>::from((&service.policy.selection.repeats, &scratch.buffers))
            .reuse_remember(
                &mut memos.reuse,
                &missed_nodes,
                input.entry.scope,
                &framed.hosted_for_memo,
            );
        Ok(RepeatSeeded::Fresh)
    }
}
impl<Y, F, G, V, M, R, P, A, L, B, I, T, D, Q, O> PublishServicePort<F>
    for EvaluateService<
        &EvaluateService<SelectedPolicies<Y, F, G, V, M, R, P, A, L, B, T, D>, I>,
        (&mut Q, &O, &mut LocateCache<L, I>),
    >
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
        let service = self.policy;
        let (buffers, observe, locate_cache) = self.binding;
        let publish_start = service
            .binding
            .enter(CrossFilePoint::EvaluatePublish.into());
        let shape = PreparedNode::from((req.plan, req.emit.node)).shape;
        let published_result =
            (|| -> Result<Option<<F::Store as Tables>::Answers>, FileRefusal> {
                let NodeTable::Materialized(table) = buffers.table(req.emit.node) else {
                    return Ok(None);
                };

                let places = V::Candidates::<'_, F::Store, _, _, _>::from((
                    &service.policy.selection.readiness,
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
                    let _admitted = M::Session::<'_, F::Store, _>::from((
                        &service.policy.selection.repeats,
                        &*buffers,
                    ))
                    .admit_evaluation(
                        evaluated_memo,
                        &MemoCandidate {
                            scope: req.scope,
                            inputs: req.carried_for_memo,
                            project: req.project_for_memo,
                            hosted: req.hosted_for_memo,
                            output: &table,
                            answer_rows: Count::from(places.len()),
                        },
                    );
                }

                let source_paths: Vec<SourcePath<'_>> = req
                    .paths
                    .into_iter()
                    .map(|path| SourcePath::from(path.as_ref()))
                    .collect();
                let published = Y::Session::<'_, F::Store, _, _>::from((
                    &service.policy.selection.answers,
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
                    places: AnswerPlaces::Indexed(&places),
                })?;
                Ok(Some(published))
            })();
        let out_rows = match &published_result {
            Ok(Some(published)) => usize::from(published.rows()),
            Ok(None) | Err(_) => 0_usize,
        };
        service.binding.leave(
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
