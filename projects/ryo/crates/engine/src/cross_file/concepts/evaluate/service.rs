//! Interleaved shard execution, per-request cross-file rule evaluation, repeat/node memo
//! seeding, and `AnswerTable::publish` driver.
use super::interface::EvaluateServicePort;
use super::types::{
    EvaluationServices, LocatedEmit, MemoAdmissionGate, PartialPresence, PublishRequest,
    ReadyEntryInput, RepeatSeeded,
};
use crate::completeness::interface::CompletenessServicePort;
use crate::completeness::interface::RestrictionServicePort as _;
use crate::completeness::types::CompletenessParts;
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::framing::types::{
    FrameEntryInput, FramedEval, GroupMemos, ShardData, ShardScratch, ShardTableCache, WorkEntry,
};
use crate::cross_file::concepts::joined::types::{PhaseInputs, PhaseResources, ShardPaths};
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::last_reader::types::RepeatEligibility;
use crate::cross_file::concepts::population::types::{CollectedPopulation, ProjectPopulationSlot};
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::readiness::types::{
    CutPresence, LocateCache, ReadinessRequest, ReadinessVerdict,
};
use crate::cross_file::concepts::repeats::interface::RepeatMemoServicePort as _;
use crate::cross_file::concepts::repeats::interface::RepeatsServicePort;
use crate::cross_file::concepts::repeats::types::{
    EvaluatedMemo, MemoCandidate, NodeReuseCandidate, NodeReuseMemo, ReuseToggle,
};
use crate::cross_file::constants::{MSG_MISSING_POPULATION_PREFIX, PROJECT_RELATION_LABEL};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{
    CrossFileAnswer, CrossFileCount, CrossFilePoint, ShardCount, ShardOrdinal,
};
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::rule_budget::interface::RuleBudgetServicePort;
use crate::rule_budget::types::BudgetCheck;
use crate::scan::concepts::answers::types::{
    AdmittedFiles, AnswerEmit, AnswerPlace, AnswerTable, AnswerWords, NodeOrigin, PublishAnswers,
};
use crate::scan::types::AbsentWord;
use crate::scan::types::RuleAnswer;
use crate::source_read::interface::SourceReadServicePort;
use crate::spread::types::{JobAnswers, TaggedAnswer};

use crate::scan::constants::MSG_BINDING_OUT_OF_RANGE;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::author::types::SourcePath;
use ryo_operators::file_run::interface::FileRunServicePort as _;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::interface::RunServicePort;

use ryo_operators::run::types::NodeTable;
use ryo_plan::partition::types::RuleCut;
use ryo_programs::load::types::ProgramAbsentWordView;
use ryo_programs::load::types::ProgramCoverageView;
use ryo_programs::load::types::ProgramCutView;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

/// Constructs a refused [`CrossFileAnswer`] for `entry`.
fn refused_answer<S>(entry: &WorkEntry, refusal: FileRefusal) -> CrossFileAnswer<S>
where
    S: Tables,
{
    CrossFileAnswer {
        request: entry.request,
        rule: entry.rule,
        answer: RuleAnswer::Refused(refusal),
        skipped: Box::new([]),
        partial: Box::new([]),
    }
}

/// Looks up a rule's active closed population (or call-local refusal) from `entry.project_slot`.
fn lookup_population<'r, S>(
    active_populations: &'r [Arc<CollectedPopulation<S::Packed>>],
    entry: &WorkEntry,
) -> Result<Option<&'r CollectedPopulation<S::Packed>>, FileRefusal>
where
    S: Tables,
{
    match &entry.project_slot {
        ProjectPopulationSlot::Active(slot) => match active_populations.get(usize::from(*slot)) {
            Some(pop) => Ok(Some(pop.as_ref())),
            None => Err(FileRefusal::Project(ProjectRefusal::from(format!(
                "{MSG_MISSING_POPULATION_PREFIX}{PROJECT_RELATION_LABEL}"
            )))),
        },
        ProjectPopulationSlot::Refused(err) => Err(err.clone()),
        ProjectPopulationSlot::None => Ok(None),
    }
}

/// Sub-service owning store factory, completeness runner, locator template, budget guard,
/// sub-services, and instrumentation for interleaved cross-file shard evaluation.
pub(super) struct EvaluateService<
    F,
    Frame,
    Readers,
    Validation,
    Reuse,
    R,
    Policy,
    Op,
    L,
    B,
    I,
    T,
    D,
> {
    /// Shared table store factory creating one worker store per shard.
    stores: Arc<F>,
    /// Completeness and operator graph evaluation sub-service.
    completeness: CompletenessParts<R, Policy, Arc<Op>>,
    /// Template locator cloned per file on each shard.
    locate: L,
    /// Per-rule memory/work budget guard.
    budget: B,
    /// Framing sub-service for host/frontier/fact binding.
    framing: Frame,
    /// Readiness sub-service for withheld and partial-read evaluation.
    readiness: Validation,
    /// Last-reader sub-service for releasing carried tables immediately after their final reader.
    last_reader: Readers,
    /// Repeats analysis sub-service for intermediate node reuse.
    repeats: Reuse,
    /// Measuring adapter.
    instruments: I,
    /// Creates worker dictionaries from frozen words.
    dictionaries: D,
    /// Supplies the empty semantic tree for each cross-file phase.
    trees: T,
}

impl<F, Frame, Readers, Validation, Reuse, R, Policy, Op, L, B, I, T, D> Debug
    for EvaluateService<F, Frame, Readers, Validation, Reuse, R, Policy, Op, L, B, I, T, D>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(EvaluateService))
            .finish_non_exhaustive()
    }
}

impl<F, Frame, Readers, Validation, Reuse, R, W, Policy, Op, L, B, I, T, D>
    EvaluateService<F, Frame, Readers, Validation, Reuse, R, Policy, Op, L, B, I, T, D>
where
    F: StoreFactory + Send + Sync,
    Frame: FramingServicePort<I>,
    Readers: LastReaderServicePort,
    Validation: ReadinessServicePort,
    Reuse: RepeatsServicePort,
    Policy: CompletenessServicePort + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
    R: Fn(F::Store) -> W + Send + Sync,
    W: RunServicePort<F::Store>,
    L: Locate + Clone + Send + Sync,
    B: RuleBudgetServicePort,
    D: InternServicePort<Instruments = I>,
    T: TreesServicePort,
    I: Instruments + Clone,
{
    /// Constructs a shard evaluation service owning its collaborators and sub-services.
    pub(super) fn new(
        EvaluationServices {
            stores,
            framing,
            last_reader,
            readiness,
            repeats,
        }: EvaluationServices<F, Frame, Readers, Validation, Reuse>,
        completeness: CompletenessParts<R, Policy, Arc<Op>>,
        locate: L,
        budget: B,
        instruments: I,
        dictionaries: D,
        trees: T,
    ) -> Self {
        Self {
            stores,
            completeness,
            locate,
            budget,
            framing,
            readiness,
            last_reader,
            repeats,
            instruments,
            dictionaries,
            trees,
        }
    }

    /// Evaluates one work entry inside a shard, always calling `request_ended` on every exit.
    fn evaluate_work_entry<H, O>(
        &self,
        data: &ShardData<'_, F::Store, H, O>,
        entry: &WorkEntry,
        scratch: &mut ShardScratch<'_, F::Store, L, I, W>,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<CrossFileAnswer<F::Store>, CrossFileError>
    where
        H: HostTables,
        O: SourceReadServicePort,
    {
        match self.budget.check(entry.rule) {
            Ok(BudgetCheck::Fits) => {}
            Ok(BudgetCheck::Exceeds) => return Ok(refused_answer(entry, FileRefusal::OverBudget)),
            Err(msg) => return Err(CrossFileError::MemoryRead(msg)),
        }

        let (Some(req), Some(binding)) = (
            data.run.requests.get(entry.request_index.0),
            data.run.bindings.get(usize::from(entry.binding.0)),
        ) else {
            return Ok(refused_answer(
                entry,
                FileRefusal::Project(ProjectRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned())),
            ));
        };

        let population = match lookup_population::<F::Store>(data.active_populations, entry) {
            Ok(pop) => pop,
            Err(refusal) => return Ok(refused_answer(entry, refusal)),
        };

        let cut = ProgramCutView::from((req.programs, entry.rule)).0;
        let coverage = ProgramCoverageView::from((req.programs, entry.rule, binding.slice)).0;
        let cut_presence = if matches!(cut, RuleCut::Split(_)) {
            CutPresence::Split
        } else {
            CutPresence::Uncut
        };

        let inputs_start = self.instruments.enter(CrossFilePoint::JoinedInputs.into());
        let readiness = self.readiness.prepare_request_readiness(&ReadinessRequest {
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
        self.instruments.leave(inputs_start, &[]);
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
            Err(refusal) => return Ok(refused_answer(entry, refusal)),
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
        let eval_result = self.evaluate_ready_entry(&ready_input, scratch, memos);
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

    /// Core evaluation of a ready entry; `evaluate_work_entry` ensures `request_ended` runs on all exits.
    fn evaluate_ready_entry<H, O>(
        &self,
        input: &ReadyEntryInput<'_, F::Store, H, O>,
        scratch: &mut ShardScratch<'_, F::Store, L, I, W>,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<RuleAnswer<F::Store>, FileRefusal>
    where
        H: HostTables,
        O: SourceReadServicePort,
    {
        let prog_start = self
            .instruments
            .enter(CrossFilePoint::EvaluateProgram.into());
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
        let framed = self.framing.frame_ready_entry(&frame_input, scratch)?;
        let reusable = if input.entry.repeat == RepeatEligibility::Repeated
            && input.partial_presence == PartialPresence::Clean
            && input.incomplete.is_empty()
            && input.skipped.is_empty()
        {
            MemoAdmissionGate::Offer
        } else {
            MemoAdmissionGate::Skip
        };
        let seeded = self.execute_or_reuse_plan(input, &framed, reusable, scratch, memos)?;
        let admit_memo = if reusable == MemoAdmissionGate::Offer && seeded == RepeatSeeded::Fresh {
            MemoAdmissionGate::Offer
        } else {
            MemoAdmissionGate::Skip
        };

        let publish_req = PublishRequest {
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
            answer_words: &scratch.answer_words,
        };
        let answer = self.publish_emit_answer(
            &mut scratch.buffers,
            &publish_req,
            input.req.observe,
            &mut scratch.locate_cache,
            &mut memos.evaluated,
        )?;

        let out_rows = match &answer {
            RuleAnswer::Rows { rows, .. } => {
                u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
            }
            RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => 0_u64,
        };
        self.instruments.leave(
            prog_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(out_rows),
            }],
        );
        Ok(answer)
    }

    /// Probes `memos.reuse` for reusable intermediate nodes, seeding hits into `scratch.buffers`
    /// and returning missed candidates for post-run retention.
    fn seed_reusable_nodes<H, O>(
        &self,
        input: &ReadyEntryInput<'_, F::Store, H, O>,
        framed: &FramedEval<'_, F::Store>,
        reusable: MemoAdmissionGate,
        scratch: &mut ShardScratch<'_, F::Store, L, I, W>,
        memos: &GroupMemos<F::Store>,
    ) -> Vec<NodeReuseCandidate>
    where
        H: HostTables,
    {
        if memos.reuse.toggle != ReuseToggle::Enabled || reusable != MemoAdmissionGate::Offer {
            return Vec::new();
        }
        let reuse_candidates = self.repeats.compute_reusable_nodes(
            input.req.programs,
            input.entry.rule,
            framed.plan,
            framed.emit.node,
            &framed.carried_nodes,
        );
        let mut missed_nodes = Vec::new();
        for &candidate in &reuse_candidates {
            if let Ok(cached) =
                Reuse::Session::<F::Store, _>::from((&self.repeats, &scratch.buffers)).reuse_get(
                    &memos.reuse,
                    candidate.node,
                    candidate.deps,
                    input.entry.scope,
                    &framed.hosted_for_memo,
                )
            {
                let hit_tok = self
                    .instruments
                    .enter(CrossFilePoint::EvaluateMemoHit.into());
                scratch.buffers.seed(candidate.node, cached);
                self.instruments.leave(hit_tok, &[]);
            } else {
                let miss_tok = self
                    .instruments
                    .enter(CrossFilePoint::EvaluateMemoMiss.into());
                missed_nodes.push(candidate);
                self.instruments.leave(miss_tok, &[]);
            }
        }
        missed_nodes
    }

    /// Runs the operator plan (or seeds from repeat/node memos) for a framed entry.
    fn execute_or_reuse_plan<H, O>(
        &self,
        input: &ReadyEntryInput<'_, F::Store, H, O>,
        framed: &FramedEval<'_, F::Store>,
        reusable: MemoAdmissionGate,
        scratch: &mut ShardScratch<'_, F::Store, L, I, W>,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<RepeatSeeded, FileRefusal>
    where
        H: HostTables,
    {
        if reusable == MemoAdmissionGate::Offer {
            let prior_start = self.instruments.enter(CrossFilePoint::RepeatsPrior.into());
            let hit = Reuse::Session::<F::Store, _>::from((&self.repeats, &scratch.buffers))
                .find_evaluated(
                    &mut memos.evaluated,
                    input.entry.scope,
                    &framed.carried_for_memo,
                    &framed.project_for_memo,
                    &framed.hosted_for_memo,
                );
            self.instruments.leave(
                prior_start,
                &[MeasurementCount {
                    name: CrossFileCount::RowsOut.into(),
                    value: CountAmount::from(u64::from(hit.is_ok())),
                }],
            );
            if let Ok(cached_table) = hit {
                scratch.buffers.seed(framed.emit.node, cached_table);
                return Ok(RepeatSeeded::Reused);
            }
        }

        let missed_nodes = self.seed_reusable_nodes(input, framed, reusable, scratch, memos);

        let frame_start = self.instruments.enter(CrossFilePoint::EvaluateFrame.into());
        let empty_tree = FileColumns::default();
        let mut admitted_cells = Vec::with_capacity(framed.admitted_files.len());
        for &id in &framed.admitted_files {
            admitted_cells.push(CellWord::from(u64::from(u32::from(id))));
        }
        let mut phase_inputs = PhaseInputs {
            admitted: &admitted_cells,
            facts: &framed.facts,
            hosted: &framed.hosted,
            frontiers: &framed.frontiers,
            empty_tree: &empty_tree,
            reader: self.trees.lookup(),
        };
        let mut phase_resources = PhaseResources {
            dictionaries: &self.dictionaries,
            symbols: &mut scratch.words,
            base_paths: scratch.paths.base_paths,
            extra_paths: &scratch.paths.extra_paths,
            absent: ProgramAbsentWordView::from(input.req.programs).0,
        };
        Policy::Restriction::<F::Store, _, _, _, _>::from((
            &self.completeness.classifier,
            &mut scratch.buffers,
            self.completeness.operators.as_ref(),
            &mut phase_inputs,
            &mut phase_resources,
        ))
        .restrict_uncertain(framed.plan, framed.emit.node, input.incomplete)
        .map_err(FileRefusal::Operator)?;
        self.instruments.leave(frame_start, &[]);
        scratch.buffers.file()(&mut phase_inputs, &mut phase_resources)
            .session()
            .run(framed.plan, framed.emit.node)
            .map_err(FileRefusal::Operator)?;

        Reuse::Session::<F::Store, _>::from((&self.repeats, &scratch.buffers)).reuse_remember(
            &mut memos.reuse,
            &missed_nodes,
            input.entry.scope,
            &framed.hosted_for_memo,
        );
        Ok(RepeatSeeded::Fresh)
    }

    /// Locates candidate emit rows when the emit node materialized a table.
    fn locate_emit_table<O>(
        buffers: &mut impl RunServicePort<F::Store>,
        req: &PublishRequest<'_, F::Store>,
        observe: &O,
        locate_cache: &mut LocateCache<L, I>,
    ) -> Result<Option<LocatedEmit<<F::Store as PackTables>::Table>>, FileRefusal>
    where
        O: SourceReadServicePort,
    {
        let shape = PreparedNode::from((req.plan, req.emit.node)).shape;
        let NodeTable::Materialized(table) = buffers.table(req.emit.node) else {
            return Ok(None);
        };
        let located = locate_cache.locate_emit_candidates(
            buffers,
            &table,
            shape,
            req.emit,
            req.file_sources,
            observe,
        );
        Ok(Some(LocatedEmit {
            places: located?,
            table,
        }))
    }
}

impl<F, Frame, Readers, Validation, Reuse, R, W, Policy, Op, L, B, I, T, D> EvaluateServicePort<F>
    for EvaluateService<F, Frame, Readers, Validation, Reuse, R, Policy, Op, L, B, I, T, D>
where
    F: StoreFactory + Send + Sync,
    Frame: FramingServicePort<I>,
    Readers: LastReaderServicePort,
    Validation: ReadinessServicePort,
    Reuse: RepeatsServicePort,
    Policy: CompletenessServicePort + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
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
    fn run_shard<H, O>(
        &self,
        data: &ShardData<'_, F::Store, H, O>,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<F::Store>, CrossFileError>
    where
        H: HostTables,
        O: SourceReadServicePort,
    {
        let shard_idx = usize::try_from(u32::from(ordinal)).unwrap_or(0_usize);
        let step = usize::try_from(u32::from(width))
            .unwrap_or(1_usize)
            .max(1_usize);

        let mut answers = JobAnswers::default();
        let mut scratch = ShardScratch {
            buffers: (self.completeness.runner)(self.stores.worker(WorkerShare(Count::from(step)))),
            words: self.dictionaries.seeded(data.shared_words),
            paths: ShardPaths::borrowing(&data.joined.paths, &data.joined.path_ids),
            answer_words: AnswerWords::new(),
            locate_cache: LocateCache::new(self.locate.clone(), self.instruments.clone()),
            table_cache: ShardTableCache::default(),
        };

        let run_result = (|| -> Result<JobAnswers<F::Store>, CrossFileError> {
            for group in data.groups.iter().skip(shard_idx).step_by(step) {
                let mut memos = GroupMemos {
                    evaluated: EvaluatedMemo::default(),
                    reuse: NodeReuseMemo::from(Count::from(group.len())),
                };
                for entry in group {
                    let result = self.evaluate_work_entry(data, entry, &mut scratch, &mut memos);
                    self.last_reader
                        .release_after_reader(data.tracker, entry.order, data.joined);
                    let answer = result?;
                    answers.entries.push(TaggedAnswer {
                        order: entry.order,
                        answer,
                    });
                }
            }
            Ok(answers)
        })();
        scratch.table_cache.release_all(&mut scratch.buffers);
        run_result
    }
    fn publish_emit_answer<O>(
        &self,
        buffers: &mut impl RunServicePort<F::Store>,
        req: &PublishRequest<'_, F::Store>,
        observe: &O,
        locate_cache: &mut LocateCache<L, I>,
        evaluated_memo: &mut EvaluatedMemo<F::Store>,
    ) -> Result<RuleAnswer<F::Store>, FileRefusal>
    where
        O: SourceReadServicePort,
    {
        let publish_start = self
            .instruments
            .enter(CrossFilePoint::EvaluatePublish.into());
        let Some(LocatedEmit { places, table }) =
            Self::locate_emit_table(buffers, req, observe, locate_cache)?
        else {
            self.instruments.leave(
                publish_start,
                &[MeasurementCount {
                    name: CrossFileCount::RowsOut.into(),
                    value: CountAmount::from(0_u64),
                }],
            );
            return Ok(RuleAnswer::Empty {
                partial: Vec::new(),
            });
        };

        if req.admit_memo == MemoAdmissionGate::Offer {
            let _admitted = Reuse::Session::<F::Store, _>::from((&self.repeats, &*buffers))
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

        let mut source_paths: Vec<SourcePath<'_>> =
            Vec::with_capacity(usize::from(Count::from(req.paths)));
        source_paths.extend(
            req.paths
                .into_iter()
                .map(|path| SourcePath::from(path.as_ref())),
        );
        let published = AnswerTable::<F::Store>::publish(
            PublishAnswers {
                words: req.answer_words,
                buffers,
                plan: req.plan,
                emit: AnswerEmit {
                    bound: req.emit,
                    rows: req.rows,
                    admitted: AdmittedFiles::Listed(req.admitted_files),
                    origin: NodeOrigin::InCell,
                },
                absent: req.absent_word,
                source: req.words,
                paths: &source_paths,
            },
            |rn| {
                let idx = usize::try_from(u32::from(rn)).unwrap_or(usize::MAX);
                Ok(places.get(idx).copied().unwrap_or(AnswerPlace {
                    line: Line::from(0_u32),
                    column: LineColumn::from(0_u32),
                }))
            },
        )?;

        let out_rows = usize::from(published.rows());
        self.instruments.leave(
            publish_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(out_rows).unwrap_or(u64::MAX)),
            }],
        );

        if out_rows == 0_usize {
            Ok(RuleAnswer::Empty {
                partial: Vec::new(),
            })
        } else {
            Ok(RuleAnswer::Rows {
                rows: published,
                words: req.answer_words.clone(),
                partial: Vec::new(),
            })
        }
    }
}
