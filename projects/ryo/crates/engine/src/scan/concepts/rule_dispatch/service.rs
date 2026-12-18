// ignore: idiomatic.arch/file-length - Cohesive per-rule dispatch service combining fast-path screening, certified publication, bounded split-rule carry, and file-local rule dispatch for one resolved binding.
//! Constructed [`RuleDispatchService`] owning fast-path screening, certified publication,
//! cut-rule carry, and file-local rule dispatch.
use super::interface::{RuleDispatchServicePort, RuleTurnServicePort};
use super::types::{
    ActiveRuleState, GroupLayoutKey, ResolvedRuleGroup, ResolvedRuleState, RuleDispatchState,
    RuleLoopContext, RuleOutputs, RuleTurnState,
};
use crate::answers::interface::{AnswersServicePort, LocationsServicePort as _};
use crate::answers::types::{AnswerPlace, AnswerWords, CertifiedLocationContext};
use crate::completeness::interface::CompletenessServicePort as _;
use crate::completeness::types::NamedPartial;
use crate::file_visit::types::{FrozenScan, GroupKey, PreparedGroup};
use crate::scan::concepts::crossing_origins::interface::{
    CrossingOriginsServicePort, CrossingTablesServicePort as _,
};
use crate::scan::concepts::crossing_origins::types::{
    CarryRestriction, CarryTableOwnership, CrossingFilterOutcome, CrossingKeyFilter,
    CrossingLookup, CrossingSlot, FilteredCrossing, KeyWordTest, NodeColumnLookup, NodeColumnRole,
    NodeKeyFilter, SharedCarry, StageCarry,
};
use crate::scan::concepts::file_relations::types::ExtentBounds;
use crate::scan::concepts::outcomes::interface::OutcomesServicePort;
use crate::scan::concepts::outcomes::types::{
    CutCarry, FrontierScope, QueuedFrontier, QueuedFrontierKind,
};
use crate::scan::concepts::rule_eval::interface::{NodeEvalServicePort, RuleEvalServicePort};
use crate::scan::concepts::rule_eval::types::{
    CutStep, LentFileLoan, LocalEmitTarget, MaterializedCut, NodeEvalContext,
};
use crate::scan::constants::{
    MSG_BINDING_MISSING, MSG_BINDING_OUT_OF_RANGE, MSG_TARGET_NOT_PREPARED,
};
use crate::scan::errors::{BindingRefusal, FileRefusal};
use crate::scan::types::{
    BindingLayout, CarriedInput, EnabledRule, FileAnswers, FileBytes, FileLanguage, PartialRead,
    RuleAnswer, RuleCount, RuleOutcome, ScanCounters, ScanOutcome, ScanPoint, SyntaxGate,
};
use crate::screen::types::{LocatedNodesIter, Verdict};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use core::ops::ControlFlow;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{NodeTable, RunCounts, StepCount};
use ryo_operators::steps::types::{PlanNodeId, StepNumber};
use ryo_plan::lower::types::BindingNumber;
use ryo_plan::partition::types::{Crossing, CrossingBound, CrossingKey, NodeDemand, RuleCut};
use ryo_programs::bind::types::{
    BoundCrossing, BoundCrossingsView, BoundCutView, BoundEmit, BoundEmitView, BoundKey,
    BoundNodeView, BoundPlanView,
};
use ryo_relations::catalog::types::NodeExtent;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence};

/// Increments a [`RuleCount`] without exposing inherent methods in `scan/types.rs`.
fn increment_rule_count(count: &mut RuleCount) {
    *count = RuleCount::from(u64::from(*count).saturating_add(1_u64));
}

/// Accumulates worker step and node counts into `counters` without exposing worker traits.
fn accumulate_run_counts(counts: RunCounts, counters: &mut ScanCounters) {
    counters.step_runs =
        StepCount::from(u64::from(counters.step_runs).saturating_add(u64::from(counts.step_runs)));
    counters.nodes_made = StepCount::from(
        u64::from(counters.nodes_made).saturating_add(u64::from(counts.nodes_made)),
    );
}

/// Classification of a file-local rule answer for accounting and instrumentation.
#[derive(Clone, Copy)]
enum LocalEmitStatus {
    /// Answer emitted one or more rows.
    Productive,
    /// Answer was empty or rejected due to syntax errors.
    Empty,
    /// Rule emission was refused.
    Refused,
}

/// Maps a [`RuleAnswer`] payload to its local status without depending on store types.
fn local_emit_status<A>(answer: &RuleAnswer<A>) -> LocalEmitStatus {
    match answer {
        RuleAnswer::Rows { .. } => LocalEmitStatus::Productive,
        RuleAnswer::Empty { .. } | RuleAnswer::SyntaxRejected => LocalEmitStatus::Empty,
        RuleAnswer::Refused(_) => LocalEmitStatus::Refused,
    }
}

/// Appends one finished rule answer to `findings`.
fn push_rule_outcome<A>(
    findings: &mut FileAnswers<A>,
    enabled: &EnabledRule,
    answer: RuleAnswer<A>,
) {
    findings.rules.push(RuleOutcome {
        binding: enabled.binding,
        answer,
    });
}

/// Whether a split-rule crossing was proved absent by screening.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CrossingScreen {
    /// Screening proved the crossing produces no rows on this file.
    ScreenedAbsent,
    /// Crossing must be evaluated or checked for shared carry reuse.
    Active,
}

/// Refusal takes precedence because no carried rows or partial reads are published on error.
fn carry_outcome(error: Option<&FileRefusal>, partials: &[PartialRead]) -> ScanOutcome {
    match (error, partials) {
        (Some(_), _) => ScanOutcome::Refused,
        (None, []) => ScanOutcome::Complete,
        (None, _) => ScanOutcome::Partial,
    }
}

/// Appends `input` into a lazily allocated carried-input list, deferring allocation while every
/// preceding crossing is [`CarriedInput::Empty`].
fn push_carried_input(
    slot: &mut Option<Vec<CarriedInput>>,
    crossing_idx: Count,
    crossing_count: Count,
    input: CarriedInput,
) {
    if let Some(vec) = slot.as_mut() {
        vec.push(input);
    } else if matches!(input, CarriedInput::Block(_)) {
        let mut vec = Vec::with_capacity(usize::from(crossing_count));
        vec.resize(usize::from(crossing_idx), CarriedInput::Empty);
        vec.push(input);
        *slot = Some(vec);
    } else {
        // Keep frontier allocation deferred until a crossing produces at least one row.
    }
}

/// Result of pre-evaluating a crossing's [`CrossingBound`] before gathering the crossing step.
enum ResolvedBound {
    /// Bound proved zero rows can match; skip gathering the crossing step.
    Empty,
    /// Bound does not filter (either `All` or fallback under partial reads).
    Unfiltered,
    /// Keep only crossing rows whose `column` value lies in the sorted node positions.
    FilterColumn(ColumnNumber, Vec<Position>),
}

/// Paired continuation state and fallible output returned by by-value dispatch transitions.
struct StepOutcome<State, Out> {
    /// Updated dispatch session continuing the rule turn.
    next: State,
    /// Result produced by the completed dispatch sub-step.
    outcome: Result<Out, FileRefusal>,
}

/// Paired continuation state and staged carry input returned without bare tuples.
struct CarryStageStep<State> {
    /// Updated dispatch session continuing the cut rule loop.
    next: State,
    /// Carried input slot recorded for the current crossing.
    input: CarriedInput,
}

/// Bound node-position filter restricted to one crossing column.
struct ColumnNodeFilter {
    /// Target column index in the crossing schema.
    column: ColumnNumber,
    /// Sorted allowed node positions for `column`.
    nodes: Vec<Position>,
}

/// Continuation and carried-input outcome of staging or skipping one crossing in `evaluate_enabled_rule`.
enum CrossingStep<'a> {
    /// Reuse a screened-absent or already recorded carried input (empty or shared carry block).
    Reuse(CarriedInput),
    /// Materialize `node` and filter/stage the resulting crossing rows.
    Evaluate {
        /// Crossing root plan node.
        node: PlanNodeId,
        /// Output schema of `node`.
        shape: &'a Shape,
        /// Pre-resolved crossing bound column filter.
        key_filter: Option<ColumnNodeFilter>,
    },
}

/// Paired continuation state and prepared crossing step returned without bare tuples.
struct CrossingPrepOutcome<'a, State> {
    /// Continuing active rule session.
    next: State,
    /// Prepared crossing action or refusal.
    outcome: Result<CrossingStep<'a>, FileRefusal>,
}

/// Outcome of resolving and checking fast-paths on a rule turn before building [`ActiveRuleState`].
enum PreparedRuleTurn<'a, 'data, 'f, 'r, S, F, Loc, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Rule finished via refusal, syntax/verdict skip, or certified exact publication.
    Done,
    /// Rule passed fast-paths and cut lookup, ready to build [`ActiveRuleState`].
    Resolved {
        /// Borrowed resolved rule state.
        resolved: ResolvedRuleState<'a, 'data, 'f, 'r, S, F, Loc, Exec>,
        /// Initial partial reads gathered from project layouts and named tables.
        partials: Vec<PartialRead>,
        /// Borrowed resolved rule cut variant.
        cut: &'a RuleCut,
    },
}

/// Decision before entering `ScanPoint::CarryGather` for one crossing step.
enum CrossingPreGather {
    /// Crossing was screened absent or already materialized by a prior unrestricted crossing.
    Reused(CarriedInput),
    /// Crossing must be gathered under `ScanPoint::CarryGather`.
    Gather(CrossingLookup),
}

/// Prepared inputs needed to evaluate one split crossing node via `NodeEvalServicePort::evaluate_cut_step`.
struct SplitStepEval<'a, Start> {
    /// Zero-based crossing step ordinal within the split cut.
    crossing_ord: Count,
    /// Registered carry slot lookup for staging.
    reg_out: CrossingLookup,
    /// Active `ScanPoint::CarryGather` measurement token.
    gather_start: Start,
    /// Target crossing plan node.
    node: PlanNodeId,
    /// Output schema of `node`.
    shape: &'a Shape,
    /// Optional resolved crossing key filter.
    key_filter: Option<ColumnNodeFilter>,
    /// Pre-bound key tests for this crossing step.
    bound_keys: &'a [BoundKey],
}

/// Result of pre-checking and preparing one split crossing step before `NodeEvalServicePort::evaluate_cut_step`.
enum SplitStepPrep<'a, State, Start> {
    /// Step resolved from screening, shared cache reuse, or a preparation refusal.
    Ready(State, Result<CarriedInput, FileRefusal>),
    /// Step requires `NodeEvalServicePort::evaluate_cut_step` on `step.node`.
    Evaluate {
        /// Updated rule session owning mutable worker borrows.
        next: State,
        /// Prepared node evaluation metadata.
        step: SplitStepEval<'a, Start>,
    },
}

/// Active rule service, measurement token, and crossings returned at split-rule entry.
struct SplitRuleStart<'a, 'b, Svc, Start> {
    /// Updated active rule dispatch handle.
    service: Svc,
    /// Active `ScanPoint::RuleCarry` instrumentation token.
    carry_start: Start,
    /// Bound crossing declarations for this split cut.
    crossings: &'a [BoundCrossing],
    /// Crossings remaining to evaluate after screening (`&[]` when all screened absent).
    eval_crossings: &'b [Crossing],
    /// Mutable crossing accumulator seeded for this split cut.
    carried: SplitCarryState,
}

/// Local emit target, drained partial reads, and continuing dispatch handle.
struct LocalEmitPrep<'b, Svc> {
    /// Continuing active rule dispatch handle.
    service: Svc,
    /// Target local emit descriptor and output row limit.
    target: LocalEmitTarget<'b>,
    /// Accumulated partial reads drained from active rule state.
    partials: Vec<PartialRead>,
}

/// Accumulated split-rule carried inputs list and first-refusal slot.
struct SplitCarryState {
    /// Total number of crossing steps in this split cut.
    crossing_count: Count,
    /// Optional accumulated crossing inputs in bound crossing order.
    inputs: Option<Vec<CarriedInput>>,
    /// Captured refusal on the first failing crossing step.
    error: Option<FileRefusal>,
}

/// Retained node evaluation, frontier publication, crossing origins, and instrumentation policies.
pub(super) struct RuleDispatchPolicies<Nodes, Publication, Origins, I> {
    /// Split frontier publication and accounting.
    frontiers: Publication,
    /// Per-rule operator evaluation sub-service.
    eval: Nodes,
    /// Crossing registry and table coordination sub-service.
    origins: Origins,
    /// Measuring adapter.
    instruments: I,
}

/// Constructed sub-service owning per-rule dispatch and scoped per-turn execution sessions.
pub(super) struct RuleDispatchService<P, State = ()> {
    /// Retained collaborators and instrumentation.
    policies: P,
    /// Idle `()` on root service, or active per-turn / resolved / active rule state.
    state: State,
}

impl<P, State> Debug for RuleDispatchService<P, State> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleDispatchService))
            .finish_non_exhaustive()
    }
}

impl<P> AsRef<P> for RuleDispatchService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

#[cfg(test)]
impl<P> RuleDispatchService<P> {
    pub(super) fn check_carry_outcome(
        error: Option<&FileRefusal>,
        partials: &[PartialRead],
    ) -> ScanOutcome {
        carry_outcome(error, partials)
    }
}

impl<Nodes, Publication, Origins, I>
    RuleDispatchService<RuleDispatchPolicies<Nodes, Publication, Origins, I>>
where
    I: Instruments,
{
    /// Constructs a [`RuleDispatchService`] owning the selected nodes, publication, origins, and instruments.
    #[must_use = "Store RuleDispatchService inside EvaluationService."]
    pub(super) fn new(
        nodes: Nodes,
        frontiers: Publication,
        origins: Origins,
        instruments: I,
    ) -> Self {
        Self {
            policies: RuleDispatchPolicies {
                frontiers,
                eval: nodes,
                origins,
                instruments,
            },
            state: (),
        }
    }
}

impl<S, Nodes, Publication, Origins, I> RuleDispatchServicePort<S>
    for RuleDispatchService<RuleDispatchPolicies<Nodes, Publication, Origins, I>>
where
    S: Tables,
    Nodes: RuleEvalServicePort<S, I>,
    Publication: OutcomesServicePort,
    Origins: CrossingOriginsServicePort,
    I: Instruments,
{
    type Origins = Origins;

    fn origins(&self) -> &Origins {
        &self.policies.origins
    }

    fn verdict(&self, verdicts: &[Verdict], index: Count) -> Verdict {
        verdicts
            .get(usize::from(index))
            .copied()
            .unwrap_or(Verdict::Run)
    }

    fn record_run_counts(&self, counts: RunCounts, counters: &mut ScanCounters) {
        accumulate_run_counts(counts, counters);
    }

    type Turn<'a, 'data, 'f, 'state, 'scan, F, Loc, Exec>
        = RuleDispatchService<
        &'a RuleDispatchPolicies<Nodes, Publication, Origins, I>,
        RuleTurnState<'a, 'data, 'f, 'state, 'scan, S, F, Loc, Exec>,
    >
    where
        Self: 'a,
        'data: 'a,
        'state: 'a,
        'scan: 'state,
        'f: 'a,
        S: 'data + 'scan,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<S> + 'state;
}

impl<'a, 'data, 'f, 'state, 'scan, D, P, S, F, Loc, Exec>
    From<(
        &'a D,
        &'a RuleLoopContext<'data, S>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
        &'a mut Loc,
    )> for RuleDispatchService<&'a P, RuleTurnState<'a, 'data, 'f, 'state, 'scan, S, F, Loc, Exec>>
where
    D: AsRef<P>,
    S: Tables,
    F: FactAccess,
    Exec: RunServicePort<S>,
{
    fn from(
        (dispatch, loop_ctx, lent, state, locate): (
            &'a D,
            &'a RuleLoopContext<'data, S>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
            &'a mut Loc,
        ),
    ) -> Self {
        Self {
            policies: dispatch.as_ref(),
            state: RuleTurnState {
                loop_ctx,
                lent,
                state,
                locate,
            },
        }
    }
}

impl<'a, 'data, 'f, 'state, 'scan, Nodes, Publication, Origins, S, F, Loc, I, Exec>
    RuleTurnServicePort
    for RuleDispatchService<
        &'a RuleDispatchPolicies<Nodes, Publication, Origins, I>,
        RuleTurnState<'a, 'data, 'f, 'state, 'scan, S, F, Loc, Exec>,
    >
where
    S: Tables,
    Nodes: RuleEvalServicePort<S, I>,
    Publication: OutcomesServicePort,
    Origins: CrossingOriginsServicePort,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    Exec: RunServicePort<S>,
    'data: 'a,
    'state: 'a,
    'scan: 'state,
    'f: 'a,
{
    fn evaluate_enabled_rule(self, rule_idx: Count, enabled: &EnabledRule) {
        let policies = self.policies;
        let frame_start = policies.instruments.enter(ScanPoint::RuleFrame.into());
        let PreparedRuleTurn::Resolved {
            resolved,
            partials,
            cut,
        } = self.resolve_rule_turn(rule_idx, enabled)
        else {
            policies.instruments.leave(frame_start, &[]);
            return;
        };
        let state = RuleDispatchService {
            policies,
            state: resolved,
        }
        .into_active_rule(partials);
        let active = RuleDispatchService { policies, state };
        match cut {
            RuleCut::ProjectOnly => active.finish_project_only(),
            RuleCut::FileLocal => {
                let eval_start = policies.instruments.enter(ScanPoint::RuleEvaluate.into());
                if let Some(prep) = active.prepare_local_emit() {
                    let worker = Nodes::Worker::from((
                        &policies.eval,
                        &prep.service.state.eval_ctx,
                        prep.service.state.worker_group,
                        prep.service.state.lent,
                        prep.service.state.locate,
                    ));
                    match NodeEvalServicePort::evaluate_local_emit(
                        worker,
                        prep.target,
                        prep.partials,
                    ) {
                        Ok(local_ans) => {
                            let done = prep
                                .service
                                .record_local_emit_outcome(local_emit_status(&local_ans));
                            push_rule_outcome(done.state.findings, done.state.enabled, local_ans);
                        }
                        Err(refusal) => prep.service.record_local_emit_refusal(refusal),
                    }
                }
                policies.instruments.leave(eval_start, &[]);
            }
            RuleCut::Split(split_cut) => {
                if let Some(SplitRuleStart {
                    service: mut split_svc,
                    carry_start,
                    crossings: bound_crossings,
                    eval_crossings,
                    mut carried,
                }) = active.begin_split_rule(&split_cut.crossing)
                {
                    for (c_idx, crossing) in eval_crossings.iter().enumerate() {
                        let crossing_ord = Count::from(c_idx);
                        let flow = match split_svc.prepare_split_step(
                            crossing_ord,
                            crossing,
                            bound_crossings,
                        ) {
                            SplitStepPrep::Ready(next, res) => {
                                next.finish_crossing_step(crossing_ord, res, &mut carried)
                            }
                            SplitStepPrep::Evaluate { next, step } => {
                                split_svc = next;
                                let worker = Nodes::Worker::from((
                                    &policies.eval,
                                    &split_svc.state.eval_ctx,
                                    split_svc.state.worker_group,
                                    split_svc.state.lent,
                                    split_svc.state.locate,
                                ));
                                let eval_res = NodeEvalServicePort::evaluate_cut_step(
                                    worker,
                                    step.node,
                                    &mut split_svc.state.partials,
                                );
                                split_svc.complete_split_step(
                                    crossing,
                                    step,
                                    eval_res,
                                    &mut carried,
                                )
                            }
                        };
                        match flow {
                            ControlFlow::Continue(next) => split_svc = next,
                            ControlFlow::Break(failed) => {
                                split_svc = failed;
                                break;
                            }
                        }
                    }
                    split_svc.finish_cut_carry(carried.inputs, carried.error, carry_start);
                }
            }
        }
        policies.instruments.leave(frame_start, &[]);
    }
}

/// Traverses a `NodeDemand` in descendant or ancestor direction.
#[derive(Clone, Copy)]
enum TraversalDirection {
    /// Strict ancestors within `extent`.
    Ancestors,
    /// Strict descendants within `extent`.
    Descendants,
}

/// Identifies the ancestor `Id` column and crossing `Child` (or fallback column `1`) when present.
struct AncestorColumns {
    /// Ancestor node-identifier column on the domain step.
    id: ColumnNumber,
    /// Child node-identifier column on the crossing step.
    child: ColumnNumber,
}

/// Resolved prepared group metadata before borrowing its mutable worker state.
struct BoundGroupSpec<'data> {
    /// Target `(load, language)` group key.
    key: GroupKey,
    /// Project layout selection for `enabled.binding`.
    layout: BindingLayout,
    /// Prepared immutable group.
    group: &'data PreparedGroup,
    /// Program-local binding ordinal.
    binding_num: BindingNumber,
}

/// Resolves `enabled.binding` and `rule_idx` into prepared group metadata without worker state.
fn resolve_binding_spec<'data>(
    rule_idx: Count,
    enabled: &EnabledRule,
    initial_refusals: &FxHashMap<Count, FileRefusal>,
    language: FileLanguage,
    shared: &'data FrozenScan<'data>,
) -> Result<BoundGroupSpec<'data>, FileRefusal> {
    if let Some(refusal) = initial_refusals.get(&rule_idx) {
        return Err(refusal.clone());
    }
    let found = match shared.bindings.get(usize::from(enabled.binding.0)) {
        None => Err(BindingRefusal::from(MSG_BINDING_OUT_OF_RANGE.to_owned())),
        Some(spec) => {
            let key = GroupKey {
                load: spec.load,
                language,
            };
            match shared.groups.get(&key) {
                Some(group) => match group.place_to_binding.get(&enabled.binding) {
                    Some(&binding_num) => Ok(BoundGroupSpec {
                        key,
                        layout: spec.layout,
                        group,
                        binding_num,
                    }),
                    None => Err(BindingRefusal::from(MSG_BINDING_MISSING.to_owned())),
                },
                None => Err(BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned())),
            }
        }
    };
    found.map_err(FileRefusal::Unbound)
}

impl<'a, 'data, 'f, 'state, 'scan, Nodes, Publication, Origins, S, F, Loc, I, Exec>
    RuleDispatchService<
        &'a RuleDispatchPolicies<Nodes, Publication, Origins, I>,
        RuleTurnState<'a, 'data, 'f, 'state, 'scan, S, F, Loc, Exec>,
    >
where
    S: Tables,
    Nodes: RuleEvalServicePort<S, I>,
    Publication: OutcomesServicePort,
    Origins: CrossingOriginsServicePort,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    Exec: RunServicePort<S>,
    'data: 'a,
    'state: 'a,
    'scan: 'state,
    'f: 'a,
{
    /// Resolves group membership, prepared program state, and screening verdict for `enabled`.
    fn resolve_rule_turn(
        self,
        rule_idx: Count,
        enabled: &EnabledRule,
    ) -> PreparedRuleTurn<'a, 'data, 'f, '_, S, F, Loc, Exec>
    where
        'data: 'a,
    {
        let policies = self.policies;
        let shared = self.state.state.shared;
        let is_cut = if shared.cut_bindings.contains(&enabled.binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let RuleTurnState {
            loop_ctx,
            lent,
            state,
            locate,
        } = self.state;
        let bound_spec = resolve_binding_spec(
            rule_idx,
            enabled,
            loop_ctx.initial_refusals,
            loop_ctx.file.language,
            shared,
        )
        .and_then(|spec| match state.groups.get_mut(&spec.key) {
            Some(worker_group) => Ok(ResolvedRuleGroup {
                key: spec.key,
                layout: spec.layout,
                group: spec.group,
                worker_group,
                binding_num: spec.binding_num,
            }),
            None => Err(FileRefusal::Unbound(BindingRefusal::from(
                MSG_TARGET_NOT_PREPARED.to_owned(),
            ))),
        });
        let ResolvedRuleGroup {
            key,
            layout,
            group,
            worker_group,
            binding_num,
        } = match bound_spec {
            Ok(found) => found,
            Err(refusal) => {
                increment_rule_count(&mut state.counters.refused);
                policies
                    .instruments
                    .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
                if is_cut == Presence::Present {
                    state.queued_frontiers.push(QueuedFrontier {
                        binding: enabled.binding,
                        request: enabled.request,
                        group: FrontierScope::Unscoped,
                        kind: QueuedFrontierKind::Refused(refusal.clone()),
                    });
                }
                push_rule_outcome(state.findings, enabled, RuleAnswer::Refused(refusal));
                return PreparedRuleTurn::Done;
            }
        };
        let verdict = loop_ctx
            .verdicts
            .get(usize::from(rule_idx))
            .copied()
            .unwrap_or(Verdict::Run);
        let tree_ref: &'a FileColumns = match &*lent {
            LentFileLoan::Lent(lent_file) => lent_file.tree,
            LentFileLoan::Absent => state.empty_tree,
        };
        let host_tables = state
            .group_host_tables
            .get(&key)
            .unwrap_or(state.empty_hosts);
        let outputs = RuleOutputs {
            group_batches: state.group_batches,
            next_block: state.next_block,
            queued_frontiers: state.queued_frontiers,
            counters: state.counters,
        };
        RuleDispatchService {
            policies,
            state: ResolvedRuleState {
                key,
                layout,
                group,
                binding_num,
                enabled,
                verdict,
                is_cut,
                shared,
                loop_ctx,
                tree_ref,
                reader_store: state.reader_store,
                host_tables,
                lent,
                worker_group,
                locate,
                outputs,
                findings: state.findings,
            },
        }
        .prepare_active_rule()
    }
}

impl<'a, 'data, 'f, 'r, Nodes, Publication, Origins, S, F, Loc, I, Exec>
    RuleDispatchService<
        &'a RuleDispatchPolicies<Nodes, Publication, Origins, I>,
        ResolvedRuleState<'a, 'data, 'f, 'r, S, F, Loc, Exec>,
    >
where
    S: Tables,
    Nodes: RuleEvalServicePort<S, I>,
    Publication: OutcomesServicePort,
    Origins: CrossingOriginsServicePort,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    Exec: RunServicePort<S>,
{
    /// Collects initial partial reads from pre-filled project layouts and named relations.
    fn collect_partials(&self) -> Vec<PartialRead> {
        let layout_partials = match self.state.layout {
            BindingLayout::Selected(layout_idx) => self
                .state
                .loop_ctx
                .populated
                .partials
                .get(&GroupLayoutKey {
                    group: self.state.key,
                    layout: layout_idx,
                })
                .map_or(&[][..], Vec::as_slice),
            BindingLayout::NoneNeeded => &[],
        };
        let named = self
            .state
            .loop_ctx
            .group_named
            .get(&self.state.key)
            .into_iter()
            .flat_map(|result| &result.partials)
            .map(|entry| NamedPartial {
                relation: &entry.relation,
                partial: &entry.value,
            });
        self.policies.eval.classifier().collect_rule_partials(
            &self.state.group.bound,
            self.state.binding_num,
            layout_partials,
            named,
        )
    }

    /// Runs fast-path bypasses/certification or returns resolved state for operator dispatch.
    fn prepare_active_rule(self) -> PreparedRuleTurn<'a, 'data, 'f, 'r, S, F, Loc, Exec> {
        let partials = self.collect_partials();
        self.try_fast_path(partials)
    }

    /// Attempts fast-path bypasses (syntax rejection, screen skip, or certified exact candidate).
    fn try_fast_path(
        self,
        partials: Vec<PartialRead>,
    ) -> PreparedRuleTurn<'a, 'data, 'f, 'r, S, F, Loc, Exec> {
        let Self { policies, state } = self;
        if state.enabled.syntax == SyntaxGate::AcceptedOnly
            && state.loop_ctx.syntax_rejected == Presence::Present
        {
            increment_rule_count(&mut state.outputs.counters.skipped);
            policies
                .instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if state.is_cut == Presence::Present {
                state.outputs.queued_frontiers.push(QueuedFrontier {
                    binding: state.enabled.binding,
                    request: state.enabled.request,
                    group: FrontierScope::Group(state.key),
                    kind: QueuedFrontierKind::SyntaxRejected,
                });
            }
            push_rule_outcome(state.findings, state.enabled, RuleAnswer::SyntaxRejected);
            return PreparedRuleTurn::Done;
        }
        if state.verdict == Verdict::Skip
            || (state.verdict == Verdict::DeferredEmpty && partials.is_empty())
        {
            increment_rule_count(&mut state.outputs.counters.skipped);
            policies
                .instruments
                .outcome(ScanPoint::ScanChecks.into(), ScanOutcome::Skipped.into());
            if state.is_cut == Presence::Present {
                if partials.is_empty() {
                    policies
                        .frontiers
                        .witness_empty_request(state.enabled, state.outputs.queued_frontiers);
                } else {
                    state.outputs.queued_frontiers.push(QueuedFrontier {
                        binding: state.enabled.binding,
                        request: state.enabled.request,
                        group: FrontierScope::Group(state.key),
                        kind: QueuedFrontierKind::Empty {
                            partial: partials.clone(),
                        },
                    });
                }
            }
            push_rule_outcome(
                state.findings,
                state.enabled,
                RuleAnswer::Empty { partial: partials },
            );
            return PreparedRuleTurn::Done;
        }
        RuleDispatchService { policies, state }.try_certified_or_activate(partials)
    }

    /// Publishes an exact-candidate fast-path binding, returning `ControlFlow::Break(())` if handled.
    fn try_publish_certified(self, partials: &[PartialRead]) -> ControlFlow<(), Self> {
        let Self { policies, state } = self;
        if state.verdict == Verdict::ExactCandidate
            && state.is_cut == Presence::Absent
            && state.layout == BindingLayout::NoneNeeded
            && partials.is_empty()
            && let Some(located) = LocatedNodesIter::from((
                &state.worker_group.screen_scratch,
                &state.group.screens,
                state.binding_num,
            ))
            .next()
            && let Ok(emit_desc) = BoundEmitView::from((&state.group.bound, state.binding_num)).0
        {
            let answer_words = &mut state.worker_group.answer_words;
            let buffers = &mut state.worker_group.buffers;
            let counters = &mut *state.outputs.counters;
            let source_bytes = state.loop_ctx.source_bytes;
            let ctx = CertifiedLocationContext {
                located,
                subject: emit_desc.subject,
                keys: &emit_desc.key,
                rows: state.enabled.rows,
                file: state.loop_ctx.file.file,
                paths: state.shared.paths,
                tree: state.tree_ref,
            };
            let user_locate = state.locate;
            let mut locate = |span| (user_locate)(span, source_bytes);
            let res = <Nodes::Publisher as AnswersServicePort>::Locations::from((
                policies.eval.publisher(),
                buffers,
                &mut locate,
            ))
            .publish_locations(answer_words, &ctx);
            let answer = match res {
                Ok(rows) if usize::from(rows.rows()) > 0_usize => {
                    increment_rule_count(&mut counters.certified);
                    increment_rule_count(&mut counters.productive);
                    RuleAnswer::Rows {
                        rows,
                        words: AnswerWords::from(&*answer_words),
                        partial: Vec::new(),
                    }
                }
                Ok(_) => {
                    increment_rule_count(&mut counters.certified);
                    increment_rule_count(&mut counters.empty);
                    RuleAnswer::Empty {
                        partial: Vec::new(),
                    }
                }
                Err(refusal) => {
                    increment_rule_count(&mut counters.refused);
                    RuleAnswer::Refused(refusal)
                }
            };
            push_rule_outcome(state.findings, state.enabled, answer);
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(Self { policies, state })
    }

    /// Publishes an exact-candidate fast-path binding or resolves `RuleCut` for dispatch.
    fn try_certified_or_activate(
        self,
        partials: Vec<PartialRead>,
    ) -> PreparedRuleTurn<'a, 'data, 'f, 'r, S, F, Loc, Exec> {
        let resolved = match self.try_publish_certified(&partials) {
            ControlFlow::Break(()) => return PreparedRuleTurn::Done,
            ControlFlow::Continue(next) => next,
        };
        let policies = resolved.policies;
        let state = resolved.state;
        match BoundCutView::from((&state.group.bound, state.binding_num)).0 {
            Ok(cut) => PreparedRuleTurn::Resolved {
                resolved: state,
                partials,
                cut,
            },
            Err(err) => {
                let active = RuleDispatchService { policies, state }.into_active_rule(partials);
                RuleDispatchService {
                    policies,
                    state: active,
                }
                .refuse_binding(BindingRefusal::from(err.to_string()));
                PreparedRuleTurn::Done
            }
        }
    }

    /// Builds the borrowed per-rule evaluation context for `ActiveRuleState`.
    fn node_eval_context(&self) -> NodeEvalContext<'a, S, S::Table> {
        let state = &self.state;
        let project_map: &[_] = match state.layout {
            BindingLayout::Selected(layout) => state
                .loop_ctx
                .populated
                .tables
                .get(&GroupLayoutKey {
                    group: state.key,
                    layout,
                })
                .map_or(&[], Vec::as_slice),
            BindingLayout::NoneNeeded => &[],
        };
        let (named_tables, named_errors): (&[_], &[_]) =
            match state.loop_ctx.group_named.get(&state.key) {
                Some(res) => (res.tables.as_slice(), res.errors.as_slice()),
                None => (&[], &[]),
            };
        let binding_hosted = state
            .shared
            .bindings
            .get(usize::from(state.enabled.binding.0))
            .map_or(&[][..], |spec| spec.hosted.as_ref());
        let raw_bytes: &[u8] = state.loop_ctx.source_bytes.into();
        NodeEvalContext {
            file: state.loop_ctx.file.file,
            path: state.loop_ctx.file.path,
            source_bytes: state.loop_ctx.source_bytes,
            tree: state.tree_ref,
            bounds: ExtentBounds {
                home: state.loop_ctx.file.file,
                elements: Count::from(usize::from(FileSummary::from(state.tree_ref).elements)),
                bytes: Count::from(raw_bytes.len()),
            },
            language_name: state.loop_ctx.language_name,
            walk: &state.group.walk,
            catalog: &state.shared.catalog,
            group: state.group,
            reader_store: state.reader_store,
            hosted: state.host_tables,
            binding_hosted,
            named_tables,
            named_errors,
            project_tables: project_map,
            syntax_rejected: state.loop_ctx.syntax_rejected,
            paths: state.shared.paths,
            file_language: state.key.language,
        }
    }

    /// Expands resolved rule state into `ActiveRuleState`.
    fn into_active_rule(
        self,
        partials: Vec<PartialRead>,
    ) -> ActiveRuleState<'a, 'data, 'f, 'r, S, F, Loc, Exec> {
        let eval_ctx = self.node_eval_context();
        let Self { state, .. } = self;
        increment_rule_count(&mut state.outputs.counters.evaluated);
        let plan = BoundPlanView::from(&state.group.bound).0;
        ActiveRuleState {
            key: state.key,
            group: state.group,
            binding_num: state.binding_num,
            enabled: state.enabled,
            verdict: state.verdict,
            is_cut: state.is_cut,
            worker_group: state.worker_group,
            lent: state.lent,
            locate: state.locate,
            outputs: state.outputs,
            findings: state.findings,
            eval_ctx,
            plan,
            partials,
            loop_marker: PhantomData,
        }
    }
}

impl<'a, Nodes, Publication, Origins, S, F, Loc, I, Exec>
    RuleDispatchService<
        &'a RuleDispatchPolicies<Nodes, Publication, Origins, I>,
        ActiveRuleState<'a, '_, '_, '_, S, F, Loc, Exec>,
    >
where
    S: Tables,
    Nodes: RuleEvalServicePort<S, I>,
    Publication: OutcomesServicePort,
    Origins: CrossingOriginsServicePort,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    I: Instruments,
    Exec: RunServicePort<S>,
{
    /// Resolves bound crossings and enters `ScanPoint::RuleCarry` before evaluating a split rule.
    fn begin_split_rule<'b>(
        self,
        cut_crossings: &'b [Crossing],
    ) -> Option<SplitRuleStart<'a, 'b, Self, I::Start>> {
        let bound_crossings =
            match BoundCrossingsView::from((&self.state.group.bound, self.state.binding_num)).0 {
                Ok(crossings) => crossings,
                Err(err) => {
                    self.refuse_binding(BindingRefusal::from(err.to_string()));
                    return None;
                }
            };
        let carry_start = self.policies.instruments.enter(ScanPoint::RuleCarry.into());
        let crossing_count = Count::from(cut_crossings.len());
        let eval_crossings =
            if self.all_crossings_screened_absent(crossing_count) == Presence::Present {
                &[]
            } else {
                cut_crossings
            };
        Some(SplitRuleStart {
            service: self,
            carry_start,
            crossings: bound_crossings,
            eval_crossings,
            carried: SplitCarryState {
                crossing_count,
                inputs: None,
                error: None,
            },
        })
    }

    /// Pre-checks screening/reuse or prepares bounds for one crossing step before `evaluate_cut_step`.
    fn prepare_split_step(
        self,
        crossing_ord: Count,
        crossing: &Crossing,
        bound_crossings: &'a [BoundCrossing],
    ) -> SplitStepPrep<'a, Self, I::Start> {
        let bound_keys = bound_crossings
            .get(usize::from(crossing_ord))
            .map_or(&[][..], |bc| bc.keys.as_ref());
        match self.pre_gather_crossing(crossing_ord) {
            CrossingPreGather::Reused(existing) => SplitStepPrep::Ready(self, Ok(existing)),
            CrossingPreGather::Gather(reg_out) => {
                let gather_start = self
                    .policies
                    .instruments
                    .enter(ScanPoint::CarryGather.into());
                let CrossingPrepOutcome { next, outcome } =
                    self.prepare_crossing_step(reg_out, crossing);
                match outcome {
                    Ok(CrossingStep::Reuse(existing)) => {
                        next.policies.instruments.leave(gather_start, &[]);
                        SplitStepPrep::Ready(next, Ok(existing))
                    }
                    Ok(CrossingStep::Evaluate {
                        node,
                        shape,
                        key_filter,
                    }) => SplitStepPrep::Evaluate {
                        next,
                        step: SplitStepEval {
                            crossing_ord,
                            reg_out,
                            gather_start,
                            node,
                            shape,
                            key_filter,
                            bound_keys,
                        },
                    },
                    Err(refusal) => {
                        next.policies.instruments.leave(gather_start, &[]);
                        SplitStepPrep::Ready(next, Err(refusal))
                    }
                }
            }
        }
    }

    /// Resolves `BoundEmitView` and prepares a `LocalEmitPrep`, refusing the binding on error.
    fn prepare_local_emit(self) -> Option<LocalEmitPrep<'a, Self>> {
        let emit_desc =
            match BoundEmitView::from((&self.state.group.bound, self.state.binding_num)).0 {
                Ok(emit_desc) => emit_desc,
                Err(err) => {
                    self.refuse_binding(BindingRefusal::from(err.to_string()));
                    return None;
                }
            };
        Some(self.local_emit_target_and_partials(emit_desc))
    }

    /// Builds a `LocalEmitTarget` and drains `partials` for local-emit evaluation.
    fn local_emit_target_and_partials(self, emit_desc: &BoundEmit) -> LocalEmitPrep<'_, Self> {
        let mut this = self;
        let partials = core::mem::take(&mut this.state.partials);
        let rows = this.state.enabled.rows;
        LocalEmitPrep {
            service: this,
            target: LocalEmitTarget { emit_desc, rows },
            partials,
        }
    }

    /// Stages `eval_res`, closes `step.gather_start`, and folds the step into `carried`.
    fn complete_split_step(
        self,
        crossing: &Crossing,
        step: SplitStepEval<'a, I::Start>,
        eval_res: Result<CutStep<S::Table>, FileRefusal>,
        carried: &mut SplitCarryState,
    ) -> ControlFlow<Self, Self> {
        let StepOutcome { next, outcome } = self.finish_evaluated_cut_step(
            crossing,
            step.shape,
            step.reg_out,
            step.key_filter.as_ref(),
            eval_res,
            step.bound_keys,
        );
        next.policies.instruments.leave(step.gather_start, &[]);
        next.finish_crossing_step(step.crossing_ord, outcome, carried)
    }

    /// Pushes an ordinary carried input or closes worker run state on carry failure.
    fn finish_crossing_step(
        self,
        crossing_ord: Count,
        outcome: Result<CarriedInput, FileRefusal>,
        carried: &mut SplitCarryState,
    ) -> ControlFlow<Self, Self> {
        match outcome {
            Ok(input) => {
                push_carried_input(
                    &mut carried.inputs,
                    crossing_ord,
                    carried.crossing_count,
                    input,
                );
                ControlFlow::Continue(self)
            }
            Err(refusal) => {
                carried.error = Some(refusal);
                ControlFlow::Break(self.record_carry_failure())
            }
        }
    }
    /// Records an empty outcome for `RuleCut::ProjectOnly` bindings.
    fn finish_project_only(self) {
        increment_rule_count(&mut self.state.outputs.counters.empty);
        push_rule_outcome(
            self.state.findings,
            self.state.enabled,
            RuleAnswer::Empty {
                partial: Vec::new(),
            },
        );
    }

    /// Keep lookup failures in the same accounting and frontier stream as dispatch refusals.
    fn refuse_binding(self, reason: BindingRefusal) {
        let refusal = FileRefusal::Unbound(reason);
        increment_rule_count(&mut self.state.outputs.counters.refused);
        self.policies
            .instruments
            .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
        if self.state.is_cut == Presence::Present {
            self.state.outputs.queued_frontiers.push(QueuedFrontier {
                binding: self.state.enabled.binding,
                request: self.state.enabled.request,
                group: FrontierScope::Group(self.state.key),
                kind: QueuedFrontierKind::Refused(refusal.clone()),
            });
        }
        push_rule_outcome(
            self.state.findings,
            self.state.enabled,
            RuleAnswer::Refused(refusal),
        );
    }

    /// Strict descendants of `seeds` strictly below `limit`, returned sorted and distinct.
    #[must_use = "Use the sorted descendant positions to restrict bounded crossings."]
    fn descendants_of(&self, seeds: &[Position], limit: Position) -> Vec<Position> {
        let limit_raw = u32::from(limit);
        let mut seen: FxHashSet<Position> = FxHashSet::default();
        let mut pending: Vec<Position> = seeds
            .iter()
            .copied()
            .filter(|&pos| u32::from(pos) < limit_raw)
            .collect();
        while let Some(parent) = pending.pop() {
            for child in self
                .policies
                .eval
                .child_rows(self.state.eval_ctx.tree, parent)
            {
                if u32::from(child) < limit_raw && seen.insert(child) {
                    pending.push(child);
                }
            }
        }
        let mut out: Vec<Position> = seen.into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Reports whether `partials` is empty, `verdict` permits screen-absent skips, and `crossing_idx`
    /// was proved absent by screening.
    fn crossing_screened_absent(&self, crossing_idx: Count) -> CrossingScreen {
        if self.state.partials.is_empty()
            && matches!(self.state.verdict, Verdict::Absent | Verdict::DeferredEmpty)
            && self.state.worker_group.screen_scratch[self.state.binding_num]
                .get(usize::from(crossing_idx))
                == Some(&Presence::Absent)
        {
            CrossingScreen::ScreenedAbsent
        } else {
            CrossingScreen::Active
        }
    }

    /// Stages one gathered crossing result (or records a shared empty) and returns the carried input.
    fn record_gathered_crossing(
        self,
        crossing: &Crossing,
        reg_out: CrossingLookup,
        gathered: Option<FilteredCrossing<S::Table>>,
    ) -> CarryStageStep<Self> {
        let batch = self
            .state
            .outputs
            .group_batches
            .entry(self.state.key)
            .or_default();
        let input = if let Some(FilteredCrossing {
            table,
            rows: rc,
            ownership,
        }) = gathered
        {
            let restriction = if self.state.partials.is_empty() {
                CarryRestriction::Unrestricted
            } else {
                CarryRestriction::Restricted
            };
            self.policies.origins.stage_entry(
                batch,
                StageCarry {
                    output: reg_out,
                    restriction,
                    table,
                    row_count: rc,
                    retained: &crossing.columns.0,
                    ownership,
                },
                self.state.outputs.next_block,
            )
        } else {
            if self.state.partials.is_empty()
                && let CrossingLookup::Registered(out_id) = reg_out
            {
                self.policies.origins.record_shared_empty(batch, out_id);
            }
            CarriedInput::Empty
        };
        CarryStageStep { next: self, input }
    }

    /// Ends worker run state and merges run counts after a failed crossing step.
    fn record_carry_failure(self) -> Self {
        accumulate_run_counts(
            self.state.worker_group.buffers.counts(),
            self.state.outputs.counters,
        );
        self.state.worker_group.buffers.ended();
        self.state.worker_group.buffers.request_ended();
        self
    }

    /// Reports `Presence::Present` iff every crossing in a split cut was proved absent by screening.
    fn all_crossings_screened_absent(&self, crossing_count: Count) -> Presence {
        let count = usize::from(crossing_count);
        if count > 0_usize
            && (0_usize..count).all(|idx| {
                self.crossing_screened_absent(Count::from(idx)) == CrossingScreen::ScreenedAbsent
            })
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Stages a successful `evaluate_cut_step` output or propagates its refusal.
    fn finish_evaluated_cut_step(
        self,
        crossing: &Crossing,
        shape: &Shape,
        reg_out: CrossingLookup,
        key_filter: Option<&ColumnNodeFilter>,
        eval_res: Result<CutStep<S::Table>, FileRefusal>,
        bound_keys: &[BoundKey],
    ) -> StepOutcome<Self, CarriedInput> {
        match eval_res {
            Ok(cut_step) => {
                let CarryStageStep { next, input } = self
                    .stage_cut_crossing(crossing, shape, reg_out, key_filter, cut_step, bound_keys);
                StepOutcome {
                    next,
                    outcome: Ok(input),
                }
            }
            Err(refusal) => StepOutcome {
                next: self,
                outcome: Err(refusal),
            },
        }
    }

    /// Checks screened-absent and shared-carry bypasses prior to entering `ScanPoint::CarryGather`.
    fn pre_gather_crossing(&self, crossing_ord: Count) -> CrossingPreGather {
        if self.crossing_screened_absent(crossing_ord) == CrossingScreen::ScreenedAbsent {
            return CrossingPreGather::Reused(CarriedInput::Empty);
        }
        let reg_out = self.policies.origins.output_of(
            &self.state.group.crossings,
            CrossingSlot {
                binding: self.state.binding_num,
                index: crossing_ord,
            },
        );
        if self.state.partials.is_empty()
            && let CrossingLookup::Registered(out_id) = reg_out
            && let Some(batch) = self.state.outputs.group_batches.get(&self.state.key)
            && let SharedCarry::Recorded(existing) =
                self.policies.origins.shared_input(batch, out_id)
        {
            return CrossingPreGather::Reused(existing);
        }
        CrossingPreGather::Gather(reg_out)
    }

    /// Resolves bounds and fast paths for one crossing step before executing `evaluate_cut_step`.
    fn prepare_crossing_step(
        self,
        reg_out: CrossingLookup,
        crossing: &Crossing,
    ) -> CrossingPrepOutcome<'a, Self> {
        let mut this = self;
        let node = match BoundNodeView::from((
            &this.state.group.bound,
            this.state.binding_num,
            crossing.step,
        ))
        .0
        {
            Ok(node) => node,
            Err(err) => {
                return CrossingPrepOutcome {
                    next: this,
                    outcome: Err(FileRefusal::Unbound(BindingRefusal::from(err.to_string()))),
                };
            }
        };
        if this.state.partials.is_empty()
            && this.state.eval_ctx.syntax_rejected == Presence::Absent
            && matches!(
                this.state.worker_group.buffers.table(node),
                NodeTable::Empty
            )
        {
            let CarryStageStep { next, input } =
                this.record_gathered_crossing(crossing, reg_out, None);
            return CrossingPrepOutcome {
                next,
                outcome: Ok(CrossingStep::Reuse(input)),
            };
        }
        let shape = PreparedNode::from((this.state.plan, node)).shape;
        let key_filter = if this.state.partials.is_empty() {
            let StepOutcome { next, outcome } = this.resolve_crossing_bound(shape, &crossing.bound);
            this = next;
            match outcome {
                Ok(ResolvedBound::Empty) => {
                    let CarryStageStep {
                        next: next_after,
                        input,
                    } = this.record_gathered_crossing(crossing, reg_out, None);
                    return CrossingPrepOutcome {
                        next: next_after,
                        outcome: Ok(CrossingStep::Reuse(input)),
                    };
                }
                Ok(ResolvedBound::Unfiltered) => None,
                Ok(ResolvedBound::FilterColumn(column, nodes)) => {
                    Some(ColumnNodeFilter { column, nodes })
                }
                Err(err) => {
                    return CrossingPrepOutcome {
                        next: this,
                        outcome: Err(err),
                    };
                }
            }
        } else {
            None
        };
        CrossingPrepOutcome {
            next: this,
            outcome: Ok(CrossingStep::Evaluate {
                node,
                shape,
                key_filter,
            }),
        }
    }

    /// Filters a materialized crossing step against resolved bounds and stages its carry block.
    fn stage_cut_crossing(
        self,
        crossing: &Crossing,
        shape: &Shape,
        reg_out: CrossingLookup,
        key_filter: Option<&ColumnNodeFilter>,
        cut_step: CutStep<S::Table>,
        bound_keys: &[BoundKey],
    ) -> CarryStageStep<Self> {
        let MaterializedCut { table, rows } = match cut_step {
            CutStep::Materialized(cut) if usize::from(cut.rows) > 0_usize => cut,
            CutStep::Materialized(_) | CutStep::Empty => {
                return self.record_gathered_crossing(crossing, reg_out, None);
            }
        };
        let gathered = if self.state.partials.is_empty() {
            let active_key_filter = match key_filter {
                Some(ColumnNodeFilter { column, nodes }) => {
                    CrossingKeyFilter::Nodes(NodeKeyFilter {
                        column: *column,
                        allowed: nodes.as_slice(),
                    })
                }
                None => CrossingKeyFilter::None,
            };
            let mut writes = self.state.worker_group.buffers.writes();
            let filtered = Origins::Tables::from((
                &self.policies.origins,
                self.state.eval_ctx.reader_store,
                &mut writes,
            ))
            .filter_crossing_table(shape, table, rows, active_key_filter, bound_keys);
            drop(writes);
            match filtered {
                CrossingFilterOutcome::Empty => None,
                CrossingFilterOutcome::Matched(entry) => Some(entry),
            }
        } else {
            Some(FilteredCrossing {
                table,
                rows,
                ownership: CarryTableOwnership::Borrowed,
            })
        };
        self.record_gathered_crossing(crossing, reg_out, gathered)
    }

    /// Closes carry measurement and publishes the queued cut-rule frontier and rule outcome.
    fn finish_cut_carry(
        self,
        inputs_carried: Option<Vec<CarriedInput>>,
        carry_error: Option<FileRefusal>,
        carry_start: I::Start,
    ) {
        self.policies.instruments.outcome(
            ScanPoint::RuleCarry.into(),
            carry_outcome(carry_error.as_ref(), &self.state.partials).into(),
        );
        self.policies.instruments.leave(carry_start, &[]);

        let carry = match (carry_error, inputs_carried) {
            (Some(error), _) => CutCarry::Refused(error),
            (None, Some(inputs)) => CutCarry::Rows(inputs),
            (None, None) => CutCarry::Empty,
        };
        let answer = match self.policies.frontiers.finish_cut_rule_frontier(
            self.state.enabled,
            self.state.key,
            carry,
            self.state.partials,
            self.state.outputs.queued_frontiers,
            self.state.outputs.counters,
        ) {
            Ok(partial) => RuleAnswer::Empty { partial },
            Err(refusal) => RuleAnswer::Refused(refusal),
        };
        push_rule_outcome(self.state.findings, self.state.enabled, answer);
    }

    /// Evaluates one non-empty cut step for crossing bound or demand resolution.
    fn evaluate_non_empty_cut(
        self,
        node: PlanNodeId,
    ) -> StepOutcome<Self, Option<MaterializedCut<S::Table>>> {
        let mut this = self;
        let eval_res = Nodes::Worker::from((
            &this.policies.eval,
            &this.state.eval_ctx,
            this.state.worker_group,
            this.state.lent,
            this.state.locate,
        ))
        .evaluate_cut_step(node, &mut this.state.partials);
        let outcome = match eval_res {
            Ok(CutStep::Materialized(cut)) if usize::from(cut.rows) > 0_usize => Ok(Some(cut)),
            Ok(CutStep::Materialized(_) | CutStep::Empty) => Ok(None),
            Err(err) => Err(err),
        };
        StepOutcome {
            next: this,
            outcome,
        }
    }

    /// Resolves a crossing's [`CrossingBound`] into an optional `(column, sorted_nodes)` filter
    /// or an early `Empty` proof before evaluating the crossing step itself.
    fn resolve_crossing_bound(
        self,
        crossing_shape: &Shape,
        bound: &CrossingBound,
    ) -> StepOutcome<Self, ResolvedBound> {
        match bound {
            CrossingBound::All => StepOutcome {
                next: self,
                outcome: Ok(ResolvedBound::Unfiltered),
            },
            CrossingBound::BelowAncestorDomain(domain_step) => {
                self.resolve_ancestor_bound(crossing_shape, *domain_step)
            }
            CrossingBound::KeyedBy { column, nodes } => {
                let StepOutcome { next, outcome } = self.eval_node_demand(nodes);
                let resolved = outcome.map(|demanded| {
                    if !next.state.partials.is_empty() {
                        ResolvedBound::Unfiltered
                    } else if demanded.is_empty() {
                        ResolvedBound::Empty
                    } else {
                        ResolvedBound::FilterColumn(*column, demanded)
                    }
                });
                StepOutcome {
                    next,
                    outcome: resolved,
                }
            }
            CrossingBound::Reachable(nodes) => {
                let NodeColumnLookup::Found(id_col) = self
                    .policies
                    .origins
                    .find_node_column(crossing_shape, NodeColumnRole::Id)
                else {
                    return StepOutcome {
                        next: self,
                        outcome: Ok(ResolvedBound::Unfiltered),
                    };
                };
                let StepOutcome { next, outcome } = self.eval_node_demand(nodes);
                let resolved = outcome.map(|demanded| {
                    if !next.state.partials.is_empty() {
                        ResolvedBound::Unfiltered
                    } else if demanded.is_empty() {
                        ResolvedBound::Empty
                    } else {
                        ResolvedBound::FilterColumn(id_col, demanded)
                    }
                });
                StepOutcome {
                    next,
                    outcome: resolved,
                }
            }
        }
    }

    /// Finds the ancestor `Id` column and crossing `Child` (or fallback column `1`) when present.
    fn ancestor_step_columns(
        &self,
        domain_node: PlanNodeId,
        crossing_shape: &Shape,
    ) -> Option<AncestorColumns> {
        let domain_shape = PreparedNode::from((self.state.plan, domain_node)).shape;
        let NodeColumnLookup::Found(id) = self
            .policies
            .origins
            .find_node_column(domain_shape, NodeColumnRole::Id)
        else {
            return None;
        };
        let child = match self
            .policies
            .origins
            .find_node_column(crossing_shape, NodeColumnRole::Child)
        {
            NodeColumnLookup::Found(col) => col,
            NodeColumnLookup::Missing => Shape::as_ref(crossing_shape)
                .get(1_usize)
                .filter(|col| col.kind == CellKind::Node)
                .map(|_| ColumnNumber::from(1_u32))?,
        };
        Some(AncestorColumns { id, child })
    }

    /// Resolves a `BelowAncestorDomain` crossing bound from the ancestor domain step's descendants.
    fn resolve_ancestor_bound(
        self,
        crossing_shape: &Shape,
        domain_step: StepNumber,
    ) -> StepOutcome<Self, ResolvedBound> {
        let domain_node = match BoundNodeView::from((
            &self.state.group.bound,
            self.state.binding_num,
            domain_step,
        ))
        .0
        {
            Ok(node) => node,
            Err(err) => {
                return StepOutcome {
                    next: self,
                    outcome: Err(FileRefusal::Unbound(BindingRefusal::from(err.to_string()))),
                };
            }
        };
        let Some(AncestorColumns {
            id: id_col,
            child: child_col,
        }) = self.ancestor_step_columns(domain_node, crossing_shape)
        else {
            return StepOutcome {
                next: self,
                outcome: Ok(ResolvedBound::Unfiltered),
            };
        };
        let StepOutcome {
            next: this,
            outcome,
        } = self.evaluate_non_empty_cut(domain_node);
        let MaterializedCut { table, rows } = match outcome {
            Ok(Some(cut)) if this.state.partials.is_empty() => cut,
            Ok(_) => {
                let bound = if this.state.partials.is_empty() {
                    ResolvedBound::Empty
                } else {
                    ResolvedBound::Unfiltered
                };
                return StepOutcome {
                    next: this,
                    outcome: Ok(bound),
                };
            }
            Err(err) => {
                return StepOutcome {
                    next: this,
                    outcome: Err(err),
                };
            }
        };
        let limit = this
            .policies
            .origins
            .extent_limit(this.state.eval_ctx.tree, NodeExtent::Embedded);
        let mut writes = this.state.worker_group.buffers.writes();
        let seeds = Origins::Tables::from((
            &this.policies.origins,
            this.state.eval_ctx.reader_store,
            &mut writes,
        ))
        .extract_filtered_node_ids(&table, rows, id_col, &[], limit);
        drop(writes);
        let descendants = this.descendants_of(&seeds, limit);
        let bound = if descendants.is_empty() {
            ResolvedBound::Empty
        } else {
            ResolvedBound::FilterColumn(child_col, descendants)
        };
        StepOutcome {
            next: this,
            outcome: Ok(bound),
        }
    }

    /// Evaluates one `NodeDemand::Column` leaf, returning unfiltered or key-matched node positions.
    fn eval_demand_column(
        self,
        step: StepNumber,
        column: ColumnNumber,
        keys: &[CrossingKey],
    ) -> StepOutcome<Self, Vec<Position>> {
        let step_node =
            match BoundNodeView::from((&self.state.group.bound, self.state.binding_num, step)).0 {
                Ok(node) => node,
                Err(err) => {
                    return StepOutcome {
                        next: self,
                        outcome: Err(FileRefusal::Unbound(BindingRefusal::from(err.to_string()))),
                    };
                }
            };
        let StepOutcome {
            next: this,
            outcome,
        } = self.evaluate_non_empty_cut(step_node);
        let MaterializedCut { table, rows } = match outcome {
            Ok(Some(cut)) if this.state.partials.is_empty() => cut,
            Ok(_) => {
                return StepOutcome {
                    next: this,
                    outcome: Ok(Vec::new()),
                };
            }
            Err(err) => {
                return StepOutcome {
                    next: this,
                    outcome: Err(err),
                };
            }
        };
        let mut key_words = Vec::with_capacity(keys.len());
        for key in keys {
            match this.policies.eval.find_word(
                &this.state.worker_group.dictionary,
                TextBytes::from(&key.text),
            ) {
                TextLookup::Found(word) => {
                    key_words.push(KeyWordTest {
                        column: key.column,
                        word: CellWord::from(u64::from(u32::from(word))),
                    });
                }
                TextLookup::Missing => {
                    return StepOutcome {
                        next: this,
                        outcome: Ok(Vec::new()),
                    };
                }
            }
        }
        let limit = this
            .policies
            .origins
            .extent_limit(this.state.eval_ctx.tree, NodeExtent::Embedded);
        let ids = {
            let mut writes = this.state.worker_group.buffers.writes();
            Origins::Tables::from((
                &this.policies.origins,
                this.state.eval_ctx.reader_store,
                &mut writes,
            ))
            .extract_filtered_node_ids(&table, rows, column, &key_words, limit)
        };
        StepOutcome {
            next: this,
            outcome: Ok(ids),
        }
    }

    /// Evaluates child positions for each non-partial parent in `inner` within `extent`.
    fn eval_demand_children(
        self,
        inner: &NodeDemand,
        extent: NodeExtent,
    ) -> StepOutcome<Self, Vec<Position>> {
        let StepOutcome {
            next: this,
            outcome,
        } = self.eval_node_demand(inner);
        let parents = match outcome {
            Ok(parents) if this.state.partials.is_empty() && !parents.is_empty() => parents,
            Ok(_) => {
                return StepOutcome {
                    next: this,
                    outcome: Ok(Vec::new()),
                };
            }
            Err(err) => {
                return StepOutcome {
                    next: this,
                    outcome: Err(err),
                };
            }
        };
        let limit_raw = u32::from(
            this.policies
                .origins
                .extent_limit(this.state.eval_ctx.tree, extent),
        );
        let mut rows = Vec::new();
        for parent in parents {
            for child in this
                .policies
                .eval
                .child_rows(this.state.eval_ctx.tree, parent)
            {
                if u32::from(child) < limit_raw {
                    rows.push(child);
                }
            }
        }
        StepOutcome {
            next: this,
            outcome: Ok(rows),
        }
    }

    /// Evaluates descendant or ancestor positions of `inner`.
    fn eval_demand_closure(
        self,
        inner: &NodeDemand,
        extent: NodeExtent,
        direction: TraversalDirection,
    ) -> StepOutcome<Self, Vec<Position>> {
        let StepOutcome {
            next: this,
            outcome,
        } = self.eval_node_demand(inner);
        let from = match outcome {
            Ok(from) if this.state.partials.is_empty() && !from.is_empty() => from,
            Ok(_) => {
                return StepOutcome {
                    next: this,
                    outcome: Ok(Vec::new()),
                };
            }
            Err(err) => {
                return StepOutcome {
                    next: this,
                    outcome: Err(err),
                };
            }
        };
        let limit = this
            .policies
            .origins
            .extent_limit(this.state.eval_ctx.tree, extent);
        let rows = match direction {
            TraversalDirection::Descendants => this.descendants_of(&from, limit),
            TraversalDirection::Ancestors => {
                this.policies
                    .origins
                    .ancestors_of(this.state.eval_ctx.tree, &from, limit)
            }
        };
        StepOutcome {
            next: this,
            outcome: Ok(rows),
        }
    }

    /// Evaluates the union of several node demand subtrees.
    fn eval_demand_union(self, parts: &[NodeDemand]) -> StepOutcome<Self, Vec<Position>> {
        let mut this = self;
        let mut all = Vec::new();
        for part in parts {
            let StepOutcome { next, outcome } = this.eval_node_demand(part);
            this = next;
            let sub = match outcome {
                Ok(sub) if this.state.partials.is_empty() => sub,
                Ok(_) => {
                    return StepOutcome {
                        next: this,
                        outcome: Ok(Vec::new()),
                    };
                }
                Err(err) => {
                    return StepOutcome {
                        next: this,
                        outcome: Err(err),
                    };
                }
            };
            all.extend(sub);
        }
        StepOutcome {
            next: this,
            outcome: Ok(all),
        }
    }

    /// Evaluates a [`NodeDemand`] tree in the current file, returning sorted distinct node positions.
    fn eval_node_demand(self, demand: &NodeDemand) -> StepOutcome<Self, Vec<Position>> {
        let StepOutcome { next, outcome } = match demand {
            NodeDemand::Column { step, column, keys } => {
                self.eval_demand_column(*step, *column, keys)
            }
            NodeDemand::Children(inner, extent) => self.eval_demand_children(inner, *extent),
            NodeDemand::Below(inner, extent) => {
                self.eval_demand_closure(inner, *extent, TraversalDirection::Descendants)
            }
            NodeDemand::Above(inner, extent) => {
                self.eval_demand_closure(inner, *extent, TraversalDirection::Ancestors)
            }
            NodeDemand::Union(parts) => self.eval_demand_union(parts),
        };
        let outcome = outcome.map(|mut out| {
            out.sort_unstable();
            out.dedup();
            out
        });
        StepOutcome { next, outcome }
    }

    /// Resets worker buffers and records a refusal for one failed file-local emission.
    fn record_local_emit_refusal(self, refusal: FileRefusal) {
        accumulate_run_counts(
            self.state.worker_group.buffers.counts(),
            self.state.outputs.counters,
        );
        self.state.worker_group.buffers.ended();
        self.state.worker_group.buffers.request_ended();
        increment_rule_count(&mut self.state.outputs.counters.refused);
        self.policies
            .instruments
            .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
        push_rule_outcome(
            self.state.findings,
            self.state.enabled,
            RuleAnswer::Refused(refusal),
        );
    }

    /// Records counters and instrumentation label for a completed file-local emission.
    fn record_local_emit_outcome(self, status: LocalEmitStatus) -> Self {
        let (bucket, label) = match status {
            LocalEmitStatus::Productive => (
                &mut self.state.outputs.counters.productive,
                ScanOutcome::Productive,
            ),
            LocalEmitStatus::Empty => (&mut self.state.outputs.counters.empty, ScanOutcome::Empty),
            LocalEmitStatus::Refused => (
                &mut self.state.outputs.counters.refused,
                ScanOutcome::Refused,
            ),
        };
        increment_rule_count(bucket);
        self.policies
            .instruments
            .outcome(ScanPoint::RuleEvaluate.into(), label.into());
        self
    }
}

impl<S> Debug for RuleLoopContext<'_, S>
where
    S: Tables,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleLoopContext))
            .field(stringify!(file), &self.file)
            .field(stringify!(syntax_rejected), &self.syntax_rejected)
            .field(stringify!(verdicts), &self.verdicts.len())
            .finish_non_exhaustive()
    }
}

impl<S, Exec> Debug for RuleDispatchState<'_, '_, S, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleDispatchState))
            .field(stringify!(groups), &self.groups.len())
            .field(stringify!(next_block), &self.next_block)
            .field(stringify!(counters), &self.counters)
            .finish_non_exhaustive()
    }
}
