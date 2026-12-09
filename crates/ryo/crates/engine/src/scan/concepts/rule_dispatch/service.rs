//! Constructed [`RuleDispatchService`] owning fast-path screening, certified publication,
//! cut-rule carry, and file-local rule dispatch.

use super::types::{
    GroupLayoutKey, QueuedFrontier, QueuedFrontierKind, ResolvedRuleGroup, RuleDispatchState,
    RuleLoopContext,
};
use crate::scan::concepts::answers::service::{CertifiedLocationContext, publish_locations};
use crate::scan::concepts::answers::types::{AnswerPlace, AnswerWords};
use crate::scan::concepts::completeness::service::{EmptinessProof, reachable_partials};
use crate::scan::concepts::crossing_origins::service::{
    CarryBatch, CarryRestriction, CrossingSlot,
};
use crate::scan::concepts::crossing_origins::types::{CarriedBlock, CarriedInput};
use crate::scan::concepts::file_relations::types::{CatalogSnapshot, ExtentBounds};
use crate::scan::concepts::file_visit::types::{
    FrozenScanState, GroupKey, GroupWorkerState, PreparedGroup,
};
use crate::scan::concepts::outcomes::types::{
    FileAnswers, PartialRead, RuleAnswer, RuleCount, RuleOutcome, ScanCounters,
};
use crate::scan::concepts::rule_eval::service::RuleEvalService;
use crate::scan::concepts::rule_eval::types::{
    LentFile, LocalEmitRequest, NodeEvalContext, NodeRunRequest,
};
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{
    BindingLayout, EnabledRule, FileBytes, FileLanguage, ScanOutcome, ScanPoint, SyntaxGate,
};
use crate::screen::types::{LocatedNodes, Verdict};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::{FactSource, SourcePath};
use ryo_operators::{FileBuffers, HostedNumber, Run, StepCount};
use ryo_plan::{BindingNumber, Cut, RuleCut};
use ryo_relations::FileId;
use ryo_table::{ByteSpan, Count, StoredRead as _, Tables};
use ryo_tree::{FileTree, Presence, TreeRead as _};
use std::collections::BTreeMap;

/// Helper to increment a [`RuleCount`] by one.
pub(crate) fn inc_rule(count: &mut RuleCount) {
    *count = RuleCount::from(u64::from(*count).saturating_add(1_u64));
}

/// Adds `buffers`' current `step_runs` and `nodes_made` into `counters` before an `ended()` reset.
pub(crate) fn flush_buffer_counts<S>(buffers: &FileBuffers<S>, counters: &mut ScanCounters)
where
    S: Tables,
{
    let run_counts = ryo_operators::run::service::counts(buffers);
    counters.step_runs = StepCount::from(
        u64::from(counters.step_runs).saturating_add(u64::from(run_counts.step_runs)),
    );
    counters.nodes_made = StepCount::from(
        u64::from(counters.nodes_made).saturating_add(u64::from(run_counts.nodes_made)),
    );
}

/// Collects all catalog, project-layout, and named partial reads for one enabled binding.
fn collect_rule_partials<S, P>(
    key: GroupKey,
    layout: BindingLayout,
    worker_group: &GroupWorkerState<S>,
    loop_ctx: &RuleLoopContext<'_, S, P>,
) -> Vec<PartialRead>
where
    S: Tables,
{
    let mut partials = worker_group.fact_cache.partials_snapshot();
    if let BindingLayout::Selected(layout_idx) = layout
        && let Some(extra) = loop_ctx.populated.partials.get(&GroupLayoutKey {
            group: key,
            layout: layout_idx,
        })
    {
        partials.extend(extra.iter().cloned());
    }
    if let Some(named_res) = loop_ctx.group_named.get(&key) {
        partials.extend(named_res.partials.values().cloned());
    }
    partials
}

/// Resolves `enabled`'s prepared group, worker group, layout, and dense binding ordinal.
fn resolve_rule_group<'a, 's, S, H>(
    enabled: &EnabledRule,
    language: FileLanguage,
    shared: &'s FrozenScanState<'s, H>,
    groups: &'a mut BTreeMap<GroupKey, GroupWorkerState<S>>,
) -> Result<ResolvedRuleGroup<'a, 's, S>, BindingRefusal>
where
    S: Tables,
{
    let spec = shared
        .bindings
        .get(usize::from(enabled.binding.0))
        .ok_or_else(|| BindingRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned()))?;
    let key = GroupKey {
        load: spec.load,
        language,
    };
    let group = shared
        .groups
        .get(&key)
        .ok_or_else(|| BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))?;
    let worker_group = groups
        .get_mut(&key)
        .ok_or_else(|| BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))?;
    let &binding_num = group
        .place_to_binding
        .get(&enabled.binding)
        .ok_or_else(|| BindingRefusal::from(MSG_BINDING_MISSING.to_owned()))?;
    Ok(ResolvedRuleGroup {
        key,
        layout: spec.layout,
        group,
        worker_group,
        binding_num,
    })
}

/// Bundled immutable rule identity and context passed to fast-path and body dispatch helpers.
struct RuleTarget<'a, S, P>
where
    S: Tables,
{
    /// Owning group key.
    key: GroupKey,
    /// Selected project layout.
    layout: BindingLayout,
    /// Prepared immutable group.
    group: &'a PreparedGroup,
    /// Dense binding ordinal in `group`.
    binding_num: BindingNumber,
    /// Enabled rule metadata.
    enabled: &'a EnabledRule,
    /// Screening verdict for this rule.
    verdict: Verdict,
    /// Whether this binding is a split cut rule.
    is_cut: Presence,
    /// Per-file loop context.
    loop_ctx: &'a RuleLoopContext<'a, S, P>,
    /// Active or empty syntax tree.
    tree_ref: &'a FileTree,
    /// Run-wide paths slice.
    paths: &'a [SourcePath<'a>],
    /// Static catalog snapshot.
    catalog: &'a CatalogSnapshot,
    /// Worker reader store handle.
    reader_store: &'a S,
    /// Worker-resident hosted tables.
    host_by_number: &'a FxHashMap<HostedNumber, Result<S::Table, FileRefusal>>,
}

/// Mutable per-rule outputs split-borrowed from [`RuleDispatchState`].
struct RuleMutable<'a, S, Loc>
where
    S: Tables,
{
    /// Mutable per-worker group state.
    worker_group: &'a mut GroupWorkerState<S>,
    /// Span-to-line/column callback backed by the worker's locator.
    locate: &'a mut Loc,
    /// Staged carry batches keyed by group.
    group_batches: &'a mut BTreeMap<GroupKey, CarryBatch<S>>,
    /// Monotonic block counter.
    next_block: &'a mut CarriedBlock,
    /// Pending frontiers vector.
    queued_frontiers: &'a mut Vec<QueuedFrontier>,
    /// Per-file counters.
    counters: &'a mut ScanCounters,
}

/// Constructed sub-service owning per-rule dispatch and its [`RuleEvalService`] child.
pub(crate) struct RuleDispatchService<S, Runner, I> {
    /// Per-rule operator evaluation sub-service.
    eval: RuleEvalService<S, Runner, I>,
    /// Measuring adapter.
    instruments: I,
}

impl<S, Runner, I> core::fmt::Debug for RuleDispatchService<S, Runner, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(RuleDispatchService))
            .finish_non_exhaustive()
    }
}

impl<S, Runner, I> RuleDispatchService<S, Runner, I>
where
    S: Tables,
    Runner: Run<S>,
    I: Instruments,
{
    /// Constructs a [`RuleDispatchService`] owning `runner` and `instruments`.
    #[must_use = "Store RuleDispatchService inside EvaluationService."]
    pub(crate) fn new(runner: Runner, instruments: I) -> Self {
        let eval = RuleEvalService::new(runner, instruments.clone());
        Self { eval, instruments }
    }

    /// Evaluates one enabled rule, updating `state`'s findings, carry batches, frontiers, and counters.
    pub(crate) fn evaluate_enabled_rule<F, H, P, Loc>(
        &self,
        rule_idx: Count,
        enabled: &EnabledRule,
        loop_ctx: &RuleLoopContext<'_, S, P>,
        lent: &mut Option<LentFile<'_, F>>,
        state: &mut RuleDispatchState<'_, '_, S, H>,
        locate: &mut Loc,
    ) where
        F: FactSource + ?Sized,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        let frame_start = self.instruments.enter(ScanPoint::RuleFrame.into());
        let shared = state.shared.state();
        let known_cut = if shared.cut_bindings.contains(&enabled.binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let resolved = match loop_ctx.initial_refusals.get(&rule_idx) {
            Some(refusal) => Err(refusal.clone()),
            None => resolve_rule_group(enabled, loop_ctx.file.language, shared, state.groups)
                .map_err(FileRefusal::Unbound),
        };
        let ResolvedRuleGroup {
            key,
            layout,
            group,
            worker_group,
            binding_num,
        } = match resolved {
            Ok(found) => found,
            Err(refusal) => {
                self.record_refused_slot(
                    enabled,
                    known_cut,
                    refusal,
                    state.queued_frontiers,
                    state.findings,
                    state.counters,
                );
                self.instruments.leave(frame_start, &[]);
                return;
            }
        };

        let cov_start = self.instruments.enter(ScanPoint::RuleCoverage.into());
        let partials = collect_rule_partials(key, layout, worker_group, loop_ctx);
        self.instruments.leave(cov_start, &[]);

        let is_cut = if matches!(
            ryo_programs::bound_cut(&group.bound, binding_num),
            RuleCut::Split(_)
        ) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let verdict = loop_ctx
            .verdicts
            .get(usize::from(rule_idx))
            .copied()
            .unwrap_or(Verdict::Run);
        let tree_ref = lent
            .as_ref()
            .map_or(state.empty_tree, |lent_file| lent_file.file.tree);
        let target = RuleTarget {
            key,
            layout,
            group,
            binding_num,
            enabled,
            verdict,
            is_cut,
            loop_ctx,
            tree_ref,
            paths: shared.paths,
            catalog: &shared.catalog,
            reader_store: state.reader_store,
            host_by_number: state.host_by_number,
        };
        let mut muts = RuleMutable {
            worker_group,
            locate,
            group_batches: state.group_batches,
            next_block: state.next_block,
            queued_frontiers: state.queued_frontiers,
            counters: state.counters,
        };
        let answer = match self.try_fast_path(&target, partials, &mut muts) {
            Ok(fast_answer) => fast_answer,
            Err(remaining) => self.run_rule_body(&target, remaining, lent, &mut muts),
        };
        state.findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer,
        });
        self.instruments.leave(frame_start, &[]);
    }

    /// Pushes a refused outcome (and a refused frontier when the binding is a cut rule).
    fn record_refused_slot(
        &self,
        enabled: &EnabledRule,
        is_cut: Presence,
        refusal: FileRefusal,
        queued_frontiers: &mut Vec<QueuedFrontier>,
        findings: &mut FileAnswers<S>,
        counters: &mut ScanCounters,
    ) {
        inc_rule(&mut counters.refused);
        self.instruments
            .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
        if is_cut == Presence::Present {
            queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: None,
                kind: QueuedFrontierKind::Refused(refusal.clone()),
            });
        }
        findings.rules.push(RuleOutcome {
            binding: enabled.binding,
            answer: RuleAnswer::Refused(refusal),
        });
    }

    /// Attempts fast-path outcomes (syntax rejection, screen skip, or certified exact candidate).
    fn try_fast_path<P, Loc>(
        &self,
        target: &RuleTarget<'_, S, P>,
        partials: Vec<PartialRead>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> Result<RuleAnswer<S>, Vec<PartialRead>>
    where
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        if target.enabled.syntax == SyntaxGate::AcceptedOnly
            && target.loop_ctx.syntax_rejected == Presence::Present
        {
            inc_rule(&mut muts.counters.skipped);
            self.instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if target.is_cut == Presence::Present {
                muts.queued_frontiers.push(QueuedFrontier {
                    binding: target.enabled.binding,
                    request: target.enabled.request,
                    group: Some(target.key),
                    kind: QueuedFrontierKind::SyntaxRejected,
                });
            }
            return Ok(RuleAnswer::SyntaxRejected);
        }
        if target.verdict == Verdict::Skip
            || (target.verdict == Verdict::DeferredEmpty && partials.is_empty())
        {
            inc_rule(&mut muts.counters.skipped);
            self.instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if target.is_cut == Presence::Present {
                muts.queued_frontiers.push(QueuedFrontier {
                    binding: target.enabled.binding,
                    request: target.enabled.request,
                    group: Some(target.key),
                    kind: QueuedFrontierKind::Empty {
                        partial: partials.clone(),
                    },
                });
            }
            return Ok(RuleAnswer::Empty { partial: partials });
        }
        if target.verdict == Verdict::ExactCandidate
            && target.is_cut == Presence::Absent
            && target.layout == BindingLayout::NoneNeeded
            && partials.is_empty()
            && let Some(located) = muts
                .worker_group
                .screen_scratch
                .located(&target.group.screens, target.binding_num)
                .next()
        {
            return Ok(self.evaluate_certified_candidate(
                target,
                located,
                &muts.worker_group.answer_words,
                &mut muts.worker_group.buffers,
                muts.locate,
                muts.counters,
            ));
        }
        Err(partials)
    }

    /// Publishes one screen-certified `ExactCandidate` rule directly from proved tree locations.
    fn evaluate_certified_candidate<P, Loc>(
        &self,
        target: &RuleTarget<'_, S, P>,
        located: LocatedNodes<'_>,
        answer_words: &AnswerWords,
        buffers: &mut FileBuffers<S>,
        locate: &mut Loc,
        counters: &mut ScanCounters,
    ) -> RuleAnswer<S>
    where
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        let pub_start = self.instruments.enter(ScanPoint::ScanPublish.into());
        let emit_desc = ryo_programs::bound_emit(&target.group.bound, target.binding_num);
        let file_id: FileId = target.loop_ctx.file.file;
        let source_bytes: FileBytes<'_> = target.loop_ctx.source_bytes;
        let ctx = CertifiedLocationContext {
            located,
            subject: emit_desc.subject,
            keys: &emit_desc.key,
            rows: target.enabled.rows,
            file: file_id,
            paths: target.paths,
            tree: target.tree_ref,
        };
        let res = publish_locations(answer_words, buffers, &ctx, |span| {
            locate(span, source_bytes)
        });
        self.instruments.leave(pub_start, &[]);
        match res {
            Ok(rows) if usize::from(rows.rows()) > 0_usize => {
                inc_rule(&mut counters.certified);
                inc_rule(&mut counters.productive);
                self.instruments
                    .outcome(ScanPoint::ScanPublish.into(), ScanOutcome::Certified.into());
                RuleAnswer::Rows {
                    rows,
                    words: answer_words.clone(),
                    partial: Vec::new(),
                }
            }
            Ok(_) => {
                inc_rule(&mut counters.certified);
                inc_rule(&mut counters.empty);
                self.instruments
                    .outcome(ScanPoint::ScanPublish.into(), ScanOutcome::Certified.into());
                RuleAnswer::Empty {
                    partial: Vec::new(),
                }
            }
            Err(refusal) => {
                inc_rule(&mut counters.refused);
                RuleAnswer::Refused(refusal)
            }
        }
    }

    /// Executes either a split cut rule or a file-local rule after fast-path screening did not exit.
    fn run_rule_body<F, P, Loc>(
        &self,
        target: &RuleTarget<'_, S, P>,
        partials: Vec<PartialRead>,
        lent: &mut Option<LentFile<'_, F>>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> RuleAnswer<S>
    where
        F: FactSource + ?Sized,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        inc_rule(&mut muts.counters.evaluated);
        let project_map = match target.layout {
            BindingLayout::Selected(layout) => target
                .loop_ctx
                .populated
                .tables
                .get(&GroupLayoutKey {
                    group: target.key,
                    layout,
                })
                .unwrap_or(target.loop_ctx.empty_map),
            BindingLayout::NoneNeeded => target.loop_ctx.empty_map,
        };
        let (named_tables_ref, named_errors_ref) =
            match target.loop_ctx.group_named.get(&target.key) {
                Some(res) => (&res.tables, &res.errors),
                None => (target.loop_ctx.empty_map, target.loop_ctx.empty_err_map),
            };
        let raw_bytes: &[u8] = target.loop_ctx.source_bytes.into();
        let eval_ctx = NodeEvalContext {
            file: target.loop_ctx.file.file,
            path: target.loop_ctx.file.path,
            source_bytes: target.loop_ctx.source_bytes,
            tree: target.tree_ref,
            bounds: ExtentBounds {
                home: target.loop_ctx.file.file,
                elements: Count::from(usize::from(target.tree_ref.element_count())),
                bytes: Count::from(raw_bytes.len()),
            },
            language_name: target.loop_ctx.language_name,
            walk: &target.group.walk,
            catalog: target.catalog,
            group: target.group,
            reader_store: target.reader_store,
            hosted: target.host_by_number,
            named_tables: named_tables_ref,
            named_errors: named_errors_ref,
            project_tables: project_map,
            syntax_rejected: target.loop_ctx.syntax_rejected,
            paths: target.paths,
        };
        let cut = ryo_programs::bound_cut(&target.group.bound, target.binding_num);
        if let RuleCut::Split(split_cut) = cut {
            self.evaluate_cut_rule(target, split_cut, partials, &eval_ctx, lent, muts)
        } else {
            self.evaluate_local_rule(target, partials, &eval_ctx, lent, muts)
        }
    }

    /// Evaluates all crossing steps of one split cut rule, staging blocks and queueing its frontier.
    fn evaluate_cut_rule<F, P, Loc>(
        &self,
        target: &RuleTarget<'_, S, P>,
        split_cut: &Cut,
        mut partials: Vec<PartialRead>,
        eval_ctx: &NodeEvalContext<'_, S>,
        lent: &mut Option<LentFile<'_, F>>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> RuleAnswer<S>
    where
        F: FactSource + ?Sized,
    {
        let plan = ryo_programs::bound_plan(&target.group.bound);
        let batch = muts.group_batches.entry(target.key).or_default();
        let carry_start = self.instruments.enter(ScanPoint::RuleCarry.into());
        let mut inputs_carried = Vec::with_capacity(split_cut.crossing.len());
        let mut carry_error: Option<FileRefusal> = None;

        for (c_idx, crossing) in split_cut.crossing.iter().enumerate() {
            let gather_start = self.instruments.enter(ScanPoint::CarryGather.into());
            let node = ryo_programs::node(&target.group.bound, target.binding_num, crossing.step);
            let run_req = NodeRunRequest {
                plan,
                node,
                ctx: eval_ctx,
            };
            let eval_res =
                self.eval
                    .evaluate_cut_step(&run_req, &mut partials, muts.worker_group, lent);
            self.instruments.leave(gather_start, &[]);
            match eval_res {
                Ok(Some((table, rc))) => {
                    let restriction = if partials.is_empty() {
                        CarryRestriction::Unrestricted
                    } else {
                        CarryRestriction::Restricted
                    };
                    let reg_out = target.group.crossings.output_of(CrossingSlot {
                        binding: target.binding_num,
                        index: Count::from(c_idx),
                    });
                    let input = batch.stage(
                        reg_out,
                        restriction,
                        table,
                        rc,
                        &crossing.columns.0,
                        muts.next_block,
                    );
                    inputs_carried.push(input);
                }
                Ok(None) => inputs_carried.push(CarriedInput::Empty),
                Err(refusal) => {
                    flush_buffer_counts(&muts.worker_group.buffers, muts.counters);
                    ryo_operators::run::service::ended(&mut muts.worker_group.buffers);
                    ryo_operators::run::service::request_ended(&mut muts.worker_group.buffers);
                    carry_error = Some(refusal);
                    break;
                }
            }
        }
        let reach_start = self
            .instruments
            .enter(ScanPoint::RuleReachablePartials.into());
        if !partials.is_empty() && carry_error.is_none() {
            let _reached = reachable_partials(
                plan,
                ryo_programs::bound_emit(&target.group.bound, target.binding_num).node,
                |_| EmptinessProof::NotProved,
            );
        }
        self.instruments.leave(reach_start, &[]);
        self.instruments.leave(carry_start, &[]);

        let (frontier_kind, answer) = if let Some(refusal) = carry_error {
            inc_rule(&mut muts.counters.refused);
            (
                QueuedFrontierKind::Refused(refusal.clone()),
                RuleAnswer::Refused(refusal),
            )
        } else {
            let any_rows = inputs_carried
                .iter()
                .any(|input| matches!(input, CarriedInput::Block(_)));
            let kind = if any_rows {
                inc_rule(&mut muts.counters.productive);
                QueuedFrontierKind::Rows {
                    inputs: inputs_carried,
                    partial: partials.clone(),
                }
            } else {
                inc_rule(&mut muts.counters.empty);
                QueuedFrontierKind::Empty {
                    partial: partials.clone(),
                }
            };
            (kind, RuleAnswer::Empty { partial: partials })
        };
        muts.queued_frontiers.push(QueuedFrontier {
            binding: target.enabled.binding,
            request: target.enabled.request,
            group: Some(target.key),
            kind: frontier_kind,
        });
        answer
    }

    /// Evaluates and publishes one file-local rule emit node.
    fn evaluate_local_rule<F, P, Loc>(
        &self,
        target: &RuleTarget<'_, S, P>,
        partials: Vec<PartialRead>,
        eval_ctx: &NodeEvalContext<'_, S>,
        lent: &mut Option<LentFile<'_, F>>,
        muts: &mut RuleMutable<'_, S, Loc>,
    ) -> RuleAnswer<S>
    where
        F: FactSource + ?Sized,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    {
        let plan = ryo_programs::bound_plan(&target.group.bound);
        let rule_eval_start = self.instruments.enter(ScanPoint::RuleEvaluate.into());
        let emit_desc = ryo_programs::bound_emit(&target.group.bound, target.binding_num);
        let source_bytes = eval_ctx.source_bytes;
        let local_req = LocalEmitRequest {
            plan,
            emit_desc,
            rows: target.enabled.rows,
            partials,
            ctx: eval_ctx,
        };
        let ans = match self
            .eval
            .evaluate_local_emit(local_req, muts.worker_group, lent, |span| {
                (muts.locate)(span, source_bytes)
            }) {
            Err(refusal) => {
                flush_buffer_counts(&muts.worker_group.buffers, muts.counters);
                ryo_operators::run::service::ended(&mut muts.worker_group.buffers);
                ryo_operators::run::service::request_ended(&mut muts.worker_group.buffers);
                inc_rule(&mut muts.counters.refused);
                self.instruments
                    .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
                RuleAnswer::Refused(refusal)
            }
            Ok(local_ans) => {
                let (bucket, label) = match &local_ans {
                    RuleAnswer::Rows { .. } => {
                        (&mut muts.counters.productive, ScanOutcome::Productive)
                    }
                    RuleAnswer::Empty { .. } | RuleAnswer::SyntaxRejected => {
                        (&mut muts.counters.empty, ScanOutcome::Empty)
                    }
                    RuleAnswer::Refused(_) => (&mut muts.counters.refused, ScanOutcome::Refused),
                };
                inc_rule(bucket);
                self.instruments
                    .outcome(ScanPoint::RuleEvaluate.into(), label.into());
                local_ans
            }
        };
        self.instruments.leave(rule_eval_start, &[]);
        ans
    }
}
