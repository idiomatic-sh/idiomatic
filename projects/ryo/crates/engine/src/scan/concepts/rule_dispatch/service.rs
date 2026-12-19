// ignore: idiomatic.arch/file-length - Cohesive per-rule dispatch service combining fast-path screening, certified publication, bounded split-rule carry, and file-local rule dispatch for one resolved binding.
//! Constructed [`RuleDispatchService`] owning fast-path screening, certified publication,
//! cut-rule carry, and file-local rule dispatch.
use super::interface::{RuleDispatchServicePort, RuleTurnServicePort};
use super::types::{GroupLayoutKey, RuleDispatchState, RuleLoopContext};
use crate::answers::interface::{AnswersServicePort, LocationsServicePort as _};
use crate::answers::types::{
    AnswerPlace, AnswerWords, CertifiedOutputContext, CertifiedPublish,
};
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
use crate::screen::types::{CertifiedNodesIter, Verdict};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::prepare::types::{PreparedNode, PreparedProgram};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::steps::types::PlanNodeId;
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
use ryo_table::table::types::{ByteSpan, CellKind, CellWord, Count, Position, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::{FileColumns, FileSummary, Presence};

/// Increments a [`RuleCount`] without exposing inherent methods in `scan/types.rs`.
fn increment_rule_count(count: &mut RuleCount) {
    *count = RuleCount::from(u64::from(*count).saturating_add(1_u64));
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

impl From<(Option<&FileRefusal>, &[PartialRead])> for ScanOutcome {
    /// Refusal takes precedence because no carried rows or partial reads are published on error.
    fn from((error, partials): (Option<&FileRefusal>, &[PartialRead])) -> Self {
        match (error, partials) {
            (Some(_), _) => Self::Refused,
            (None, []) => Self::Complete,
            (None, _) => Self::Partial,
        }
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

/// Instrumentation label queued from helper transitions to the active `RuleTurnServicePort`.
#[derive(Clone, Copy)]
struct OutcomeEvent {
    /// Target measurement point.
    point: ScanPoint,
    /// Classification label recorded on `point`.
    outcome: ScanOutcome,
}

/// Outcome details for a rule resolved before entering file-local or split execution.
#[derive(Clone, Copy)]
struct EmptyRuleOutcome {
    /// Whether `outcomes.witness_empty_request` should emit an empty witness frontier.
    witness_empty: Presence,
    /// Optional instrumentation outcome event to record before leaving `RuleFrame`.
    event: Option<OutcomeEvent>,
}

/// Decision returned after resolving fast-path screening, exact publication eligibility, or cut type.
enum FastPathDecision<'a> {
    /// Turn already recorded its rule outcome and optional frontier.
    Finished(EmptyRuleOutcome),
    /// Turn qualifies for generalized certified exact-candidate publication.
    PublishCertified(&'a BoundEmit),
    /// Turn must execute a `FileLocal` rule emission.
    FileLocal(LocalEmitTarget<'a>),
    /// Turn must evaluate a `Split` rule across its cut crossings.
    Split(SplitCutState<'a>),
}

/// Active split-rule crossings state prepared for [`RuleDispatchTurnWriter::drive_split_step`].
struct SplitCutState<'a> {
    /// Bound crossing declarations for this split cut.
    crossings: &'a [BoundCrossing],
    /// Crossings remaining to evaluate after screening (`&[]` when all screened absent).
    eval_crossings: &'a [Crossing],
    /// Accumulated carried inputs and first refusal.
    carried: SplitCarryState,
}

/// Mutable loop state advancing across every crossing in a split rule.
struct SplitLoopState<'a, Table> {
    /// Bound crossing declarations.
    crossings: &'a [BoundCrossing],
    /// Crossings remaining to evaluate after screening.
    eval_crossings: &'a [Crossing],
    /// Zero-based crossing ordinal currently running.
    crossing_ord: Count,
    /// Whether `ScanPoint::CarryGather` is open for the current crossing.
    in_gather: Presence,
    /// Whether a refusal halted the split cut and is awaiting final `LeaveGather`.
    halted: Presence,
    /// Current single-crossing phase.
    phase: CrossingPhase<'a, Table>,
    /// Accumulated carried inputs and first refusal.
    carried: SplitCarryState,
}

/// Next action requested by [`RuleDispatchTurnWriter::drive_split_step`].
enum SplitDriver<'a> {
    /// Enter (`Presence::Present`) or leave (`Presence::Absent`) `ScanPoint::CarryGather`.
    GatherSpan(Presence),
    /// Evaluate `PlanNodeId` via `NodeEvalServicePort::evaluate_cut_step`.
    EvalCut(PlanNodeId),
    /// Run a pure dictionary or tree traversal query on `RuleDispatchService`.
    Query(CrossingQuery<'a>),
    /// Split cut loop finished across all crossings (or halted on refusal).
    Finished,
}

/// Shared metadata identifying the main crossing plan node being resolved.
#[derive(Clone, Copy)]
struct CrossingTarget<'a> {
    /// Crossing plan node.
    node: PlanNodeId,
    /// Schema of `node`.
    shape: &'a Shape,
    /// Registered carry slot lookup for staging.
    reg_out: CrossingLookup,
}

/// Prepared state carried into [`RuleDispatchTurnWriter::step_wait_main_cut`].
struct WaitMainTarget<'a> {
    /// Output schema of the crossing step.
    shape: &'a Shape,
    /// Registered carry slot lookup.
    reg_out: CrossingLookup,
    /// Resolved crossing bound column filter (`None` when unfiltered).
    key_filter: Option<ColumnNodeFilter>,
}

/// Prepared frame and carry instrumentation spans closed when finishing a split rule.
struct FrameCarrySpans<Start> {
    /// Active `ScanPoint::RuleFrame` token.
    frame: Start,
    /// Active `ScanPoint::RuleCarry` token.
    carry: Start,
}

/// Destination buffers and spans consumed when finishing a split frontier.
struct SplitFinishPacket<'r, 's, Start, A> {
    /// Enabled rule metadata.
    enabled: &'r EnabledRule,
    /// Owning prepared group key.
    key: GroupKey,
    /// Active `RuleFrame` and `RuleCarry` spans.
    spans: FrameCarrySpans<Start>,
    /// Queued frontier stream receiving cut-rule carry payloads.
    queued_frontiers: &'s mut Vec<QueuedFrontier>,
    /// Scan counters updated by frontier emission.
    counters: &'s mut ScanCounters,
    /// File answers receiving the finished `RuleOutcome`.
    findings: &'s mut FileAnswers<A>,
}

/// Paired continuation state and fallible output returned by by-value dispatch transitions.
struct EvalStep<State, Out> {
    /// Updated dispatch session continuing the rule turn.
    next: State,
    /// Output produced by the completed step.
    value: Out,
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

/// Bound cut and crossing descriptor supplied to `finish_crossing_step`.
#[derive(Clone, Copy)]
struct CrossingMeta<'a> {
    /// Zero-based crossing ordinal within the split cut.
    crossing_ord: Count,
    /// Crossing plan descriptor.
    crossing: &'a Crossing,
    /// Pre-bound key tests for this crossing step.
    bound_keys: &'a [BoundKey],
}

/// Continuation and non-split carried state accumulator.
struct SplitCarryState {
    /// Total number of crossing steps in this split cut.
    crossing_count: Count,
    /// Optional accumulated crossing inputs in bound crossing order.
    inputs: Option<Vec<CarriedInput>>,
    /// Captured refusal on the first failing crossing step.
    error: Option<FileRefusal>,
}

/// Decision before entering `ScanPoint::CarryGather` for one crossing step.
enum CrossingPreGather {
    /// Crossing was screened absent or already materialized by a prior unrestricted crossing.
    Reused(CarriedInput),
    /// Crossing must be gathered under `ScanPoint::CarryGather`.
    Gather(CrossingLookup),
}

/// Top-level crossing bound consumer awaiting a resolved node position list.
#[derive(Clone, Copy)]
enum BoundTop {
    /// `CrossingBound::KeyedBy`: filter `column` by demanded positions.
    Keyed(ColumnNumber),
    /// `CrossingBound::Reachable`: filter `id_col` by demanded positions.
    Reachable(ColumnNumber),
}

/// Recursive `NodeDemand` frame waiting on an inner child demand's sorted node positions.
enum DemandFrame<'c> {
    /// Filter direct child positions of inner parents within `extent`.
    Children(NodeExtent),
    /// Collect strict descendant positions of inner seeds within `extent`.
    Below(NodeExtent),
    /// Collect strict ancestor positions of inner seeds within `extent`.
    Above(NodeExtent),
    /// Accumulate remaining branches of `NodeDemand::Union`.
    Union {
        /// Remaining `Union` sub-demands to evaluate.
        rest: &'c [NodeDemand],
        /// Node positions collected from completed sibling branches.
        acc: Vec<Position>,
    },
}

/// Tree or dictionary query delegated by `RuleDispatchTurnWriter` to `RuleDispatchService`.
enum CrossingQuery<'c> {
    /// Resolve word identifiers in the group dictionary for `CrossingKey` tests.
    FindWords(&'c [CrossingKey]),
    /// Traverse strict tree descendants of `seeds` strictly below `limit`.
    Descendants {
        /// Exclusive position ceiling (`limit`).
        limit: Position,
        /// Seed node positions.
        seeds: Vec<Position>,
    },
    /// Collect direct tree children of `parents` strictly below `limit`.
    Children {
        /// Exclusive position ceiling (`limit`).
        limit: Position,
        /// Parent node positions.
        parents: Vec<Position>,
    },
}

/// External input delivered back into the per-crossing state machine loop.
enum StepDriverInput<Table> {
    /// Initial transition on step entry or immediately after `EnterGather`.
    Start,
    /// Outcome of evaluating one `PlanNodeId` cut step via `NodeEvalServicePort::evaluate_cut_step`.
    Cut(Result<CutStep<Table>, FileRefusal>),
    /// Resolved key word tests (or `None` if any word was absent from the group dictionary).
    Words(Option<Vec<KeyWordTest>>),
    /// Tree positions resolved by `Descendants` or `Children`.
    Positions(Vec<Position>),
}

/// Whether a completed crossing step continues to the next crossing or halts on refusal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CrossingStatus {
    /// Crossing succeeded and staged its optional input.
    Continue,
    /// Crossing refused and halted the split cut.
    Halted,
}

/// Next action requested by the per-crossing state machine loop.
enum CrossingDriver<'c> {
    /// Enter `ScanPoint::CarryGather` and resume immediately.
    EnterGather,
    /// Evaluate `PlanNodeId` via `NodeEvalServicePort::evaluate_cut_step`.
    EvalCut(PlanNodeId),
    /// Run a pure dictionary or tree traversal query on `RuleDispatchService`.
    Query(CrossingQuery<'c>),
    /// Crossing completed or halted on refusal.
    Done(CrossingStatus),
}

/// Leaf wait state inside a `NodeDemand` traversal.
enum DemandWait<'a, Table> {
    /// Awaiting `evaluate_cut_step` for a `NodeDemand::Column` leaf.
    ColumnCut {
        /// Column extracted from the materialized cut table.
        column: ColumnNumber,
        /// Key word predicates required on rows of the cut table.
        keys: &'a [CrossingKey],
    },
    /// Awaiting `FindWords` resolution for `NodeDemand::Column`.
    ColumnWords {
        /// Materialized demand table waiting for word-filtered extraction.
        table: Table,
        /// Row count of `table`.
        rows: RowCount,
        /// Column extracted after filtering.
        column: ColumnNumber,
    },
    /// Awaiting `Descendants` or `Children` tree positions for an active `DemandFrame`.
    Positions,
}

/// Active `NodeDemand` traversal state awaiting an external query or cut result.
struct DemandResume<'a, Table> {
    /// Outer target and active `NodeDemand` stack.
    ctx: DemandDescentCtx<'a>,
    /// Current leaf operation waiting on external input.
    wait: DemandWait<'a, Table>,
}

/// Explicit state machine phase advancing one split-rule crossing step without collaborator params.
enum CrossingPhase<'a, Table> {
    /// Pre-gather screening and shared-carry lookup before opening `CarryGather`.
    PreGather,
    /// Inside `CarryGather`: resolve `BoundNodeView`, fast-empty node check, and crossing bound.
    ResolveBound {
        /// Registered output slot lookup for this crossing.
        reg_out: CrossingLookup,
    },
    /// Awaiting `evaluate_cut_step` for `CrossingBound::BelowAncestorDomain`.
    WaitAncestorCut {
        /// Main crossing plan node target.
        target: CrossingTarget<'a>,
        /// Resolved ancestor ID and crossing child column ordinals.
        cols: AncestorColumns,
    },
    /// Awaiting `Descendants` positions for `BelowAncestorDomain`.
    WaitAncestorDescendants {
        /// Main crossing plan node target.
        target: CrossingTarget<'a>,
        /// Crossing child column filtered by descendants.
        child_col: ColumnNumber,
    },
    /// Awaiting cut, word lookup, or child/descendant traversal for a `NodeDemand`.
    WaitDemand(DemandResume<'a, Table>),
    /// Awaiting `evaluate_cut_step` for the crossing's main `PlanNodeId`.
    WaitMainCut(WaitMainTarget<'a>),
}

/// Constructed sub-service owning per-rule dispatch and scoped per-turn execution sessions.
pub(super) struct RuleDispatchService<Nodes, Publication, Origins, I> {
    /// Split frontier publication and accounting.
    frontiers: Publication,
    /// Per-rule operator evaluation sub-service.
    eval: Nodes,
    /// Crossing registry and table coordination sub-service.
    origins: Origins,
    /// Measuring adapter.
    instruments: I,
}

impl<Nodes, Publication, Origins, I> Debug for RuleDispatchService<Nodes, Publication, Origins, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleDispatchService))
            .finish_non_exhaustive()
    }
}

/// Immutable prepared group, layout, cut flags, and tree resolved for one rule turn.
struct ResolvedRuleData<'a, 'r> {
    /// Owning group key.
    key: GroupKey,
    /// Selected project layout for this binding.
    layout: BindingLayout,
    /// Prepared immutable group.
    group: &'a PreparedGroup,
    /// Dense binding ordinal in `group`.
    binding_num: BindingNumber,
    /// Enabled rule metadata.
    enabled: &'r EnabledRule,
    /// Screening verdict for this rule.
    verdict: Verdict,
    /// Whether this binding is a split cut rule.
    is_cut: Presence,
    /// Lent tree for this file visit (`state.empty_tree` when absent).
    tree: &'a FileColumns,
    /// Merged plan of this binding.
    plan: &'a PreparedProgram,
}

/// Scoped rule-turn writer borrowing worker buffers and read-only file inputs for one enabled rule.
pub(super) struct RuleDispatchTurnWriter<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
where
    S: Tables,
    Exec: RunServicePort<S>,
{
    /// Owning dispatch service.
    owner: &'a Owner,
    /// File inputs and screening verdicts.
    loop_ctx: &'a RuleLoopContext<'data, S>,
    /// Provider loan for lazy fills and syntax rendering.
    lent: &'a mut LentFileLoan<'f, F>,
    /// Exclusive loan of worker buffers and publication destinations.
    state: &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
    /// Span locator for this file.
    locate: &'a mut Loc,
}

impl<Nodes, Publication, Origins, I> RuleDispatchService<Nodes, Publication, Origins, I>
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
            frontiers,
            eval: nodes,
            origins,
            instruments,
        }
    }

    /// Leaves the active `RuleFrame` span after optionally recording an outcome event.
    fn leave_rule_frame(&self, frame_start: I::Start, event: Option<OutcomeEvent>) {
        if let Some(OutcomeEvent { point, outcome }) = event {
            self.instruments.outcome(point.into(), outcome.into());
        }
        self.instruments.leave(frame_start, &[]);
    }

    /// Enters (`Presence::Present`) or leaves (`Presence::Absent`) `ScanPoint::CarryGather`.
    fn toggle_gather_span(&self, slot: &mut Option<I::Start>, enter: Presence) {
        match enter {
            Presence::Present => {
                *slot = Some(self.instruments.enter(ScanPoint::CarryGather.into()));
            }
            Presence::Absent => {
                if let Some(tok) = slot.take() {
                    self.instruments.leave(tok, &[]);
                }
            }
        }
    }

    /// Records the file-local evaluation outcome, closes `RuleEvaluate`, and leaves `RuleFrame`.
    fn finish_local_frame(&self, frame_start: I::Start, eval_start: I::Start, event: OutcomeEvent) {
        self.instruments
            .outcome(event.point.into(), event.outcome.into());
        self.instruments.leave(eval_start, &[]);
        self.instruments.leave(frame_start, &[]);
    }

    /// Witnesses an empty cut frontier if needed and closes `RuleFrame`.
    fn finish_empty_frame(
        &self,
        frame_start: I::Start,
        enabled: &EnabledRule,
        done: EmptyRuleOutcome,
        queued_frontiers: &mut Vec<QueuedFrontier>,
    ) where
        Publication: OutcomesServicePort,
    {
        if done.witness_empty == Presence::Present {
            self.frontiers
                .witness_empty_request(enabled, queued_frontiers);
        }
        self.leave_rule_frame(frame_start, done.event);
    }

    /// Closes carry measurement, publishes the queued cut-rule frontier, records the answer, and leaves `RuleFrame`.
    fn finish_cut_frame<A>(
        &self,
        packet: SplitFinishPacket<'_, '_, I::Start, A>,
        carried: SplitCarryState,
        partials: Vec<PartialRead>,
    ) where
        Publication: OutcomesServicePort,
    {
        self.instruments.outcome(
            ScanPoint::RuleCarry.into(),
            ScanOutcome::from((carried.error.as_ref(), partials.as_slice())).into(),
        );
        self.instruments.leave(packet.spans.carry, &[]);
        let carry = match (carried.error, carried.inputs) {
            (Some(error), _) => CutCarry::Refused(error),
            (None, Some(inputs)) => CutCarry::Rows(inputs),
            (None, None) => CutCarry::Empty,
        };
        let answer = match self.frontiers.finish_cut_rule_frontier(
            packet.enabled,
            packet.key,
            carry,
            partials,
            packet.queued_frontiers,
            packet.counters,
        ) {
            Ok(partial) => RuleAnswer::Empty { partial },
            Err(refusal) => RuleAnswer::Refused(refusal),
        };
        push_rule_outcome(packet.findings, packet.enabled, answer);
        self.instruments.leave(packet.spans.frame, &[]);
    }
}

impl<S, Nodes, Publication, Origins, I> RuleDispatchServicePort<S>
    for RuleDispatchService<Nodes, Publication, Origins, I>
where
    S: Tables,
    Nodes: RuleEvalServicePort<S, I>,
    Publication: OutcomesServicePort,
    Origins: CrossingOriginsServicePort,
    I: Instruments,
{
    type Kit = I;
    type Eval = Nodes;
    type Origins = Origins;

    fn eval(&self) -> &Nodes {
        &self.eval
    }

    fn origins(&self) -> &Origins {
        &self.origins
    }

    type Turn<'a, 'data, 'f, 'state, 'scan, F, Loc, Exec>
        = RuleDispatchTurnWriter<'a, 'data, 'f, 'state, 'scan, Self, S, F, Loc, Exec>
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

impl<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
    RuleDispatchTurnWriter<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
where
    S: Tables,
    F: FactAccess,
    Exec: RunServicePort<S>,
{
    /// Binds an owning dispatch policy, per-file context, lent file loan, state, and locator.
    pub(super) fn with(
        owner: &'a Owner,
        loop_ctx: &'a RuleLoopContext<'data, S>,
        lent: &'a mut LentFileLoan<'f, F>,
        state: &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
        locate: &'a mut Loc,
    ) -> Self {
        Self {
            owner,
            loop_ctx,
            lent,
            state,
            locate,
        }
    }
}

impl<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
    From<(
        &'a Owner,
        &'a RuleLoopContext<'data, S>,
        &'a mut LentFileLoan<'f, F>,
        &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
        &'a mut Loc,
    )> for RuleDispatchTurnWriter<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
where
    S: Tables,
    F: FactAccess,
    Exec: RunServicePort<S>,
{
    fn from(
        (owner, loop_ctx, lent, state, locate): (
            &'a Owner,
            &'a RuleLoopContext<'data, S>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
            &'a mut Loc,
        ),
    ) -> Self {
        Self::with(owner, loop_ctx, lent, state, locate)
    }
}

impl<'a, 'data, 'f, 'state, 'scan, Nodes, Publication, Origins, S, F, Loc, I, Exec>
    RuleTurnServicePort
    for RuleDispatchTurnWriter<
        'a,
        'data,
        'f,
        'state,
        'scan,
        RuleDispatchService<Nodes, Publication, Origins, I>,
        S,
        F,
        Loc,
        Exec,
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
    fn evaluate_enabled_rule(mut self, rule_idx: Count, enabled: &EnabledRule) {
        let owner = self.owner;
        let frame_start = owner.instruments.enter(ScanPoint::RuleFrame.into());
        let EvalStep {
            next: prepared,
            value: resolved,
        } = match self.prepare_turn(rule_idx, enabled) {
            Ok(step) => step,
            Err(event) => return owner.leave_rule_frame(frame_start, Some(event)),
        };
        self = prepared;
        let mut partials = self.collect_rule_partials(&resolved);
        let EvalStep {
            next: decided,
            value: decision,
        } = match self.decide_fast_path(&resolved, &mut partials) {
            Ok(step) => step,
            Err(event) => return owner.leave_rule_frame(frame_start, Some(event)),
        };
        self = decided;
        let split_state = match decision {
            FastPathDecision::Finished(done) => {
                return owner.finish_empty_frame(
                    frame_start,
                    enabled,
                    done,
                    self.state.queued_frontiers,
                );
            }
            FastPathDecision::PublishCertified(emit_desc) => {
                match self.publish_certified_rule(&resolved, emit_desc) {
                    CertifiedRuleOutcome::Published => {
                        return owner.leave_rule_frame(frame_start, None);
                    }
                    CertifiedRuleOutcome::Fallback(this) => {
                        increment_rule_count(&mut this.state.counters.evaluated);
                        let eval_start = owner.instruments.enter(ScanPoint::RuleEvaluate.into());
                        let target = LocalEmitTarget {
                            emit_desc,
                            rows: resolved.enabled.rows,
                        };
                        let event = this.evaluate_local_rule(&resolved, target, partials);
                        return owner.finish_local_frame(frame_start, eval_start, event);
                    }
                }
            }
            FastPathDecision::FileLocal(target) => {
                let eval_start = owner.instruments.enter(ScanPoint::RuleEvaluate.into());
                let event = self.evaluate_local_rule(&resolved, target, partials);
                return owner.finish_local_frame(frame_start, eval_start, event);
            }
            FastPathDecision::Split(split) => split,
        };
        let carry_start = owner.instruments.enter(ScanPoint::RuleCarry.into());
        let mut loop_state = new_split_loop_state(split_state);
        let mut gather_start: Option<I::Start> = None;
        let mut driver_in = StepDriverInput::Start;
        loop {
            let step = self.drive_split_step(&resolved, &mut loop_state, driver_in, &partials);
            self = step.next;
            driver_in = match step.value {
                SplitDriver::GatherSpan(enter) => {
                    owner.toggle_gather_span(&mut gather_start, enter);
                    StepDriverInput::Start
                }
                SplitDriver::EvalCut(node) => {
                    let eval_ctx = self.node_eval_context(&resolved);
                    StepDriverInput::Cut(match self.state.groups.get_mut(&resolved.key) {
                        Some(wg) => NodeEvalServicePort::evaluate_cut_step(
                            Nodes::Worker::from((
                                &owner.eval,
                                &eval_ctx,
                                wg,
                                self.lent,
                                self.locate,
                            )),
                            node,
                            &mut partials,
                        ),
                        None => Err(unbound_target_refusal()),
                    })
                }
                SplitDriver::Query(query) => {
                    self.fulfill_crossing_query(resolved.key, resolved.tree, query)
                }
                SplitDriver::Finished => break,
            };
        }
        let spans = FrameCarrySpans {
            frame: frame_start,
            carry: carry_start,
        };
        owner.finish_cut_frame(
            self.into_cut_packet(enabled, resolved.key, spans),
            loop_state.carried,
            partials,
        );
    }
}

/// Outcome of attempting generalized certified publication for one exact-candidate rule.
enum CertifiedRuleOutcome<T> {
    /// Certified rows (or refusal) were recorded on `findings`.
    Published,
    /// Certificate could not be published safely (e.g. invalid UTF-8/span/kind); run operators.
    Fallback(T),
}

/// Identifies the ancestor `Id` column and crossing `Child` (or fallback column `1`) when present.
#[derive(Clone, Copy)]
struct AncestorColumns {
    /// Ancestor node-identifier column on the domain step.
    id: ColumnNumber,
    /// Child node-identifier column on the crossing step.
    child: ColumnNumber,
}

/// Builds the default `OutcomeEvent` when a file-local binding lacks its prepared group.
fn local_refused_event() -> OutcomeEvent {
    OutcomeEvent {
        point: ScanPoint::RuleEvaluate,
        outcome: ScanOutcome::Refused,
    }
}

/// Initializes a [`SplitLoopState`] from a prepared `SplitCutState`.
fn new_split_loop_state<Table>(split: SplitCutState<'_>) -> SplitLoopState<'_, Table> {
    SplitLoopState {
        crossings: split.crossings,
        eval_crossings: split.eval_crossings,
        crossing_ord: Count::from(0_usize),
        in_gather: Presence::Absent,
        halted: Presence::Absent,
        phase: CrossingPhase::PreGather,
        carried: split.carried,
    }
}

/// Resolved prepared group metadata before borrowing its mutable worker state.
struct BoundGroupSpec<'a> {
    /// Target `(load, language)` group key.
    key: GroupKey,
    /// Project layout selection for `enabled.binding`.
    layout: BindingLayout,
    /// Prepared immutable group.
    group: &'a PreparedGroup,
    /// Program-local binding ordinal.
    binding_num: BindingNumber,
}

/// Returns pre-bound key tests slice for crossing index `crossing_ord`.
fn bound_keys_for(crossings: &[BoundCrossing], crossing_ord: Count) -> &[BoundKey] {
    crossings
        .get(usize::from(crossing_ord))
        .map_or(&[][..], |bc| bc.keys.as_ref())
}

/// Builds a binding refusal when a previously resolved target group disappeared from `state.groups`.
fn unbound_target_refusal() -> FileRefusal {
    FileRefusal::Unbound(BindingRefusal::from(MSG_TARGET_NOT_PREPARED.to_owned()))
}

/// Sorts and deduplicates node positions returned by a `NodeDemand` branch.
fn sort_unique_positions(mut positions: Vec<Position>) -> Vec<Position> {
    positions.sort_unstable();
    positions.dedup();
    positions
}

/// Resolves `enabled.binding` and `rule_idx` into prepared group metadata without worker state.
fn resolve_binding_spec<'a>(
    rule_idx: Count,
    enabled: &EnabledRule,
    initial_refusals: &FxHashMap<Count, FileRefusal>,
    language: FileLanguage,
    shared: &'a FrozenScan<'a>,
) -> Result<BoundGroupSpec<'a>, FileRefusal> {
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

impl<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
    RuleDispatchTurnWriter<'a, 'data, 'f, 'state, 'scan, Owner, S, F, Loc, Exec>
where
    Owner: RuleDispatchServicePort<S>,
    S: Tables,
    F: FactAccess,
    Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace,
    Exec: RunServicePort<S>,
    'data: 'a,
    'state: 'a,
    'scan: 'state,
    'f: 'a,
{
    /// Collects initial partial reads from pre-filled project layouts and named relations.
    fn collect_rule_partials(&self, resolved: &ResolvedRuleData<'_, '_>) -> Vec<PartialRead> {
        let layout_partials = match resolved.layout {
            BindingLayout::Selected(layout_idx) => self
                .loop_ctx
                .populated
                .partials
                .get(&GroupLayoutKey {
                    group: resolved.key,
                    layout: layout_idx,
                })
                .map_or(&[][..], Vec::as_slice),
            BindingLayout::NoneNeeded => &[],
        };
        let named = self
            .loop_ctx
            .group_named
            .get(&resolved.key)
            .into_iter()
            .flat_map(|result| &result.partials)
            .map(|entry| NamedPartial {
                relation: &entry.relation,
                partial: &entry.value,
            });
        self.owner.eval().classifier().collect_rule_partials(
            &resolved.group.bound,
            resolved.binding_num,
            layout_partials,
            named,
        )
    }

    /// Executes a pure dictionary word lookup or syntax-tree traversal query without collaborator state.
    fn fulfill_crossing_query(
        &self,
        key: GroupKey,
        tree: &FileColumns,
        query: CrossingQuery<'_>,
    ) -> StepDriverInput<S::Table> {
        let Some(dict) = self.state.groups.get(&key).map(|wg| &wg.dictionary) else {
            return StepDriverInput::Start;
        };
        match query {
            CrossingQuery::FindWords(keys) => {
                let mut key_words = Vec::with_capacity(keys.len());
                for key_spec in keys {
                    match self
                        .owner
                        .eval()
                        .find_word(dict, TextBytes::from(&key_spec.text))
                    {
                        TextLookup::Found(word) => key_words.push(KeyWordTest {
                            column: key_spec.column,
                            word: CellWord::from(u64::from(u32::from(word))),
                        }),
                        TextLookup::Missing => return StepDriverInput::Words(None),
                    }
                }
                StepDriverInput::Words(Some(key_words))
            }
            CrossingQuery::Descendants { limit, seeds } => {
                let limit_raw = u32::from(limit);
                let mut seen: FxHashSet<Position> = FxHashSet::default();
                let mut pending: Vec<Position> = seeds
                    .into_iter()
                    .filter(|&pos| u32::from(pos) < limit_raw)
                    .collect();
                while let Some(parent) = pending.pop() {
                    for child in self.owner.eval().child_rows(tree, parent) {
                        if u32::from(child) < limit_raw && seen.insert(child) {
                            pending.push(child);
                        }
                    }
                }
                let mut out: Vec<Position> = seen.into_iter().collect();
                out.sort_unstable();
                StepDriverInput::Positions(out)
            }
            CrossingQuery::Children { limit, parents } => {
                let limit_raw = u32::from(limit);
                let mut rows = Vec::new();
                for parent in parents {
                    for child in self.owner.eval().child_rows(tree, parent) {
                        if u32::from(child) < limit_raw {
                            rows.push(child);
                        }
                    }
                }
                StepDriverInput::Positions(rows)
            }
        }
    }

    /// Publishes generalized certified exact-candidate rows and records counters and answer rows,
    /// returning `CertifiedRuleOutcome::Fallback(self)` when validation requires operator evaluation.
    fn publish_certified_rule(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        emit_desc: &'a BoundEmit,
    ) -> CertifiedRuleOutcome<Self> {
        let this = self;
        let Some(wg) = this.state.groups.get_mut(&resolved.key) else {
            return CertifiedRuleOutcome::Fallback(this);
        };
        let Some(certified) = CertifiedNodesIter::from((
            &wg.screen_scratch,
            &resolved.group.screens,
            resolved.binding_num,
        ))
        .next() else {
            return CertifiedRuleOutcome::Fallback(this);
        };
        let plan = BoundPlanView::from(&resolved.group.bound).0;
        let shape = PreparedNode::from((plan, emit_desc.node)).shape;
        let ctx = CertifiedOutputContext {
            certified,
            shape,
            subject: emit_desc.subject,
            keys: &emit_desc.key,
            rows: resolved.enabled.rows,
            file: this.loop_ctx.file.file,
            paths: this.state.shared.paths,
            tree: resolved.tree,
            tree_lookup: this.owner.eval().tree_lookup(),
            source_bytes: ByteSlice::from(<&[u8]>::from(this.loop_ctx.source_bytes)),
            kind_words: resolved.group.kind_words.as_ref(),
            text_kinds: &resolved.group.text_kinds,
            absent: resolved.group.absent,
            dictionary: &wg.dictionary,
        };
        let mut locate = |span| (this.locate)(span, this.loop_ctx.source_bytes);
        let res = <<Owner::Eval as RuleEvalServicePort<S, Owner::Kit>>::Publisher as AnswersServicePort>::Locations::from((
            this.owner.eval().publisher(),
            &mut *wg.buffers,
            &mut locate,
        ))
        .publish_certified(&mut wg.answer_words, &ctx);
        let counters = &mut *this.state.counters;
        let wg_answer_words = this
            .state
            .groups
            .get(&resolved.key)
            .map(|group_state| AnswerWords::from(&group_state.answer_words))
            .unwrap_or_default();
        let answer = match res {
            Ok(CertifiedPublish::Fallback) => return CertifiedRuleOutcome::Fallback(this),
            Ok(CertifiedPublish::Published(rows)) if usize::from(rows.rows()) > 0_usize => {
                increment_rule_count(&mut counters.certified);
                increment_rule_count(&mut counters.productive);
                RuleAnswer::Rows {
                    rows,
                    words: wg_answer_words,
                    partial: Vec::new(),
                }
            }
            Ok(CertifiedPublish::Published(_)) => {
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
        push_rule_outcome(this.state.findings, resolved.enabled, answer);
        CertifiedRuleOutcome::Published
    }

    /// Evaluates one file-local rule target, updates counters/findings, and returns its event.
    fn evaluate_local_rule(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        target: LocalEmitTarget<'a>,
        partials: Vec<PartialRead>,
    ) -> OutcomeEvent {
        let this = self;
        let eval_ctx = this.node_eval_context(resolved);
        let res = this.state.groups.get_mut(&resolved.key).map(|wg| {
            NodeEvalServicePort::evaluate_local_emit(
                <Owner::Eval as RuleEvalServicePort<S, Owner::Kit>>::Worker::from((
                    this.owner.eval(),
                    &eval_ctx,
                    wg,
                    this.lent,
                    this.locate,
                )),
                target,
                partials,
            )
        });
        let Some(res) = res else {
            return local_refused_event();
        };
        match res {
            Ok(local_ans) => {
                let status = local_emit_status(&local_ans);
                let (bucket, label) = match status {
                    LocalEmitStatus::Productive => {
                        (&mut this.state.counters.productive, ScanOutcome::Productive)
                    }
                    LocalEmitStatus::Empty => (&mut this.state.counters.empty, ScanOutcome::Empty),
                    LocalEmitStatus::Refused => {
                        (&mut this.state.counters.refused, ScanOutcome::Refused)
                    }
                };
                increment_rule_count(bucket);
                push_rule_outcome(this.state.findings, resolved.enabled, local_ans);
                OutcomeEvent {
                    point: ScanPoint::RuleEvaluate,
                    outcome: label,
                }
            }
            Err(refusal) => {
                if let Some(wg) = this.state.groups.get_mut(&resolved.key) {
                    *this.state.counters += wg.buffers.counts();
                    wg.buffers.ended();
                    wg.buffers.request_ended();
                }
                increment_rule_count(&mut this.state.counters.refused);
                push_rule_outcome(
                    this.state.findings,
                    resolved.enabled,
                    RuleAnswer::Refused(refusal),
                );
                OutcomeEvent {
                    point: ScanPoint::RuleEvaluate,
                    outcome: ScanOutcome::Refused,
                }
            }
        }
    }

    /// Resolves group membership and checks the syntax gate before collecting partials.
    fn prepare_turn<'r>(
        self,
        rule_idx: Count,
        enabled: &'r EnabledRule,
    ) -> Result<EvalStep<Self, ResolvedRuleData<'a, 'r>>, OutcomeEvent> {
        let this = self;
        let shared = this.state.shared;
        let is_cut = if shared.cut_bindings.contains(&enabled.binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let spec = match resolve_binding_spec(
            rule_idx,
            enabled,
            this.loop_ctx.initial_refusals,
            this.loop_ctx.file.language,
            shared,
        ) {
            Ok(spec) if this.state.groups.contains_key(&spec.key) => spec,
            Ok(_) => {
                return Err(this.record_unbound_refusal(enabled, is_cut, unbound_target_refusal()));
            }
            Err(refusal) => return Err(this.record_unbound_refusal(enabled, is_cut, refusal)),
        };
        if enabled.syntax == SyntaxGate::AcceptedOnly
            && this.loop_ctx.syntax_rejected == Presence::Present
        {
            increment_rule_count(&mut this.state.counters.skipped);
            if is_cut == Presence::Present {
                this.state.queued_frontiers.push(QueuedFrontier {
                    binding: enabled.binding,
                    request: enabled.request,
                    group: FrontierScope::Group(spec.key),
                    kind: QueuedFrontierKind::SyntaxRejected,
                });
            }
            push_rule_outcome(this.state.findings, enabled, RuleAnswer::SyntaxRejected);
            return Err(OutcomeEvent {
                point: ScanPoint::ScanChecks,
                outcome: ScanOutcome::Skipped,
            });
        }
        let verdict = Verdict::from((this.loop_ctx.verdicts, rule_idx));
        let tree: &'a FileColumns = match &*this.lent {
            LentFileLoan::Lent(lent_file) => lent_file.tree,
            LentFileLoan::Absent => this.state.empty_tree,
        };
        let plan = BoundPlanView::from(&spec.group.bound).0;
        Ok(EvalStep {
            next: this,
            value: ResolvedRuleData {
                key: spec.key,
                layout: spec.layout,
                group: spec.group,
                binding_num: spec.binding_num,
                enabled,
                verdict,
                is_cut,
                tree,
                plan,
            },
        })
    }

    /// Records a binding-resolution refusal in counters, optional frontier stream, and findings.
    fn record_unbound_refusal(
        self,
        enabled: &EnabledRule,
        is_cut: Presence,
        refusal: FileRefusal,
    ) -> OutcomeEvent {
        let this = self;
        increment_rule_count(&mut this.state.counters.refused);
        if is_cut == Presence::Present {
            this.state.queued_frontiers.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: FrontierScope::Unscoped,
                kind: QueuedFrontierKind::Refused(refusal.clone()),
            });
        }
        push_rule_outcome(this.state.findings, enabled, RuleAnswer::Refused(refusal));
        OutcomeEvent {
            point: ScanPoint::RuleEvaluate,
            outcome: ScanOutcome::Refused,
        }
    }

    /// Builds the borrowed per-rule evaluation context for `resolved`.
    fn node_eval_context(
        &self,
        resolved: &ResolvedRuleData<'a, '_>,
    ) -> NodeEvalContext<'a, S, S::Table> {
        let host_tables = self
            .state
            .group_host_tables
            .get(&resolved.key)
            .unwrap_or(self.state.empty_hosts);
        let project_tables: &[_] = match resolved.layout {
            BindingLayout::Selected(layout) => self
                .loop_ctx
                .populated
                .tables
                .get(&GroupLayoutKey {
                    group: resolved.key,
                    layout,
                })
                .map_or(&[], Vec::as_slice),
            BindingLayout::NoneNeeded => &[],
        };
        let (named_tables, named_errors): (&[_], &[_]) =
            match self.loop_ctx.group_named.get(&resolved.key) {
                Some(res) => (res.tables.as_slice(), res.errors.as_slice()),
                None => (&[], &[]),
            };
        let binding_hosted = self
            .state
            .shared
            .bindings
            .get(usize::from(resolved.enabled.binding.0))
            .map_or(&[][..], |binding| binding.hosted.as_ref());
        let raw_bytes: &[u8] = self.loop_ctx.source_bytes.into();
        NodeEvalContext {
            file: self.loop_ctx.file.file,
            path: self.loop_ctx.file.path,
            source_bytes: self.loop_ctx.source_bytes,
            tree: resolved.tree,
            bounds: ExtentBounds {
                home: self.loop_ctx.file.file,
                elements: Count::from(usize::from(FileSummary::from(resolved.tree).elements)),
                bytes: Count::from(raw_bytes.len()),
            },
            language_name: self.loop_ctx.language_name,
            walk: &resolved.group.walk,
            catalog: &self.state.shared.catalog,
            group: resolved.group,
            reader_store: self.state.reader_store,
            hosted: host_tables,
            binding_hosted,
            named_tables,
            named_errors,
            project_tables,
            syntax_rejected: self.loop_ctx.syntax_rejected,
            paths: self.state.shared.paths,
            file_language: resolved.key.language,
        }
    }

    /// Records screening skip counters, empty frontier, and rule answer before returning `Finished`.
    fn record_skip_decision(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        partials: &mut Vec<PartialRead>,
    ) -> EvalStep<Self, FastPathDecision<'a>> {
        let this = self;
        increment_rule_count(&mut this.state.counters.skipped);
        let mut witness_empty = Presence::Absent;
        let partial = core::mem::take(partials);
        if resolved.is_cut == Presence::Present {
            if partial.is_empty() {
                witness_empty = Presence::Present;
            } else {
                this.state.queued_frontiers.push(QueuedFrontier {
                    binding: resolved.enabled.binding,
                    request: resolved.enabled.request,
                    group: FrontierScope::Group(resolved.key),
                    kind: QueuedFrontierKind::Empty {
                        partial: partial.clone(),
                    },
                });
            }
        }
        push_rule_outcome(
            this.state.findings,
            resolved.enabled,
            RuleAnswer::Empty { partial },
        );
        EvalStep {
            next: this,
            value: FastPathDecision::Finished(EmptyRuleOutcome {
                witness_empty,
                event: Some(OutcomeEvent {
                    point: ScanPoint::ScanChecks,
                    outcome: ScanOutcome::Skipped,
                }),
            }),
        }
    }

    /// Checks certified exact-candidate location publication eligibility without evaluating nodes.
    fn certified_emit_decision(
        &self,
        resolved: &ResolvedRuleData<'a, '_>,
        partials: &[PartialRead],
    ) -> Option<FastPathDecision<'a>> {
        if resolved.verdict == Verdict::ExactCandidate
            && resolved.is_cut == Presence::Absent
            && resolved.layout == BindingLayout::NoneNeeded
            && partials.is_empty()
            && self
                .state
                .groups
                .get(&resolved.key)
                .and_then(|wg| {
                    CertifiedNodesIter::from((
                        &wg.screen_scratch,
                        &resolved.group.screens,
                        resolved.binding_num,
                    ))
                    .next()
                })
                .is_some()
            && let Ok(emit_desc) =
                BoundEmitView::from((&resolved.group.bound, resolved.binding_num)).0
        {
            Some(FastPathDecision::PublishCertified(emit_desc))
        } else {
            None
        }
    }

    /// Evaluates fast-path skips, exact-candidate eligibility, or `BoundCutView` dispatch mode.
    fn decide_fast_path(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        partials: &mut Vec<PartialRead>,
    ) -> Result<EvalStep<Self, FastPathDecision<'a>>, OutcomeEvent> {
        let this = self;
        if resolved.verdict == Verdict::Skip
            || (resolved.verdict == Verdict::DeferredEmpty && partials.is_empty())
        {
            return Ok(this.record_skip_decision(resolved, partials));
        }
        if let Some(certified) = this.certified_emit_decision(resolved, partials) {
            return Ok(EvalStep {
                next: this,
                value: certified,
            });
        }
        increment_rule_count(&mut this.state.counters.evaluated);
        let cut = match BoundCutView::from((&resolved.group.bound, resolved.binding_num)).0 {
            Ok(cut) => cut,
            Err(err) => {
                return Err(
                    this.record_resolved_refusal(resolved, BindingRefusal::from(err.to_string()))
                );
            }
        };
        let decision = match cut {
            RuleCut::ProjectOnly => {
                increment_rule_count(&mut this.state.counters.empty);
                push_rule_outcome(
                    this.state.findings,
                    resolved.enabled,
                    RuleAnswer::Empty {
                        partial: Vec::new(),
                    },
                );
                FastPathDecision::Finished(EmptyRuleOutcome {
                    witness_empty: Presence::Absent,
                    event: None,
                })
            }
            RuleCut::FileLocal => {
                let emit_desc =
                    match BoundEmitView::from((&resolved.group.bound, resolved.binding_num)).0 {
                        Ok(emit_desc) => emit_desc,
                        Err(err) => {
                            return Err(this.record_resolved_refusal(
                                resolved,
                                BindingRefusal::from(err.to_string()),
                            ));
                        }
                    };
                FastPathDecision::FileLocal(LocalEmitTarget {
                    emit_desc,
                    rows: resolved.enabled.rows,
                })
            }
            RuleCut::Split(split_cut) => {
                let bound_crossings =
                    match BoundCrossingsView::from((&resolved.group.bound, resolved.binding_num)).0
                    {
                        Ok(crossings) => crossings,
                        Err(err) => {
                            return Err(this.record_resolved_refusal(
                                resolved,
                                BindingRefusal::from(err.to_string()),
                            ));
                        }
                    };
                let crossing_count = Count::from(split_cut.crossing.len());
                let eval_crossings =
                    if this.all_crossings_screened_absent(resolved, crossing_count, partials)
                        == Presence::Present
                    {
                        &[][..]
                    } else {
                        split_cut.crossing.as_slice()
                    };
                FastPathDecision::Split(SplitCutState {
                    crossings: bound_crossings,
                    eval_crossings,
                    carried: SplitCarryState {
                        crossing_count,
                        inputs: None,
                        error: None,
                    },
                })
            }
        };
        Ok(EvalStep {
            next: this,
            value: decision,
        })
    }

    /// Extracts mutable frontier, counter, and findings sinks when closing a split rule turn.
    fn into_cut_packet<'r, Start>(
        self,
        enabled: &'r EnabledRule,
        key: GroupKey,
        spans: FrameCarrySpans<Start>,
    ) -> SplitFinishPacket<'r, 'a, Start, S::Answers> {
        SplitFinishPacket {
            enabled,
            key,
            spans,
            queued_frontiers: self.state.queued_frontiers,
            counters: self.state.counters,
            findings: self.state.findings,
        }
    }

    /// Keeps lookup failures in the same accounting and frontier stream as dispatch refusals.
    fn record_resolved_refusal(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        reason: BindingRefusal,
    ) -> OutcomeEvent {
        let this = self;
        let refusal = FileRefusal::Unbound(reason);
        increment_rule_count(&mut this.state.counters.refused);
        if resolved.is_cut == Presence::Present {
            this.state.queued_frontiers.push(QueuedFrontier {
                binding: resolved.enabled.binding,
                request: resolved.enabled.request,
                group: FrontierScope::Group(resolved.key),
                kind: QueuedFrontierKind::Refused(refusal.clone()),
            });
        }
        push_rule_outcome(
            this.state.findings,
            resolved.enabled,
            RuleAnswer::Refused(refusal),
        );
        OutcomeEvent {
            point: ScanPoint::RuleEvaluate,
            outcome: ScanOutcome::Refused,
        }
    }

    /// Reports whether `partials` is empty, `verdict` permits screen-absent skips, and `crossing_idx`
    /// was proved absent by screening.
    fn crossing_screened_absent(
        &self,
        resolved: &ResolvedRuleData<'a, '_>,
        crossing_idx: Count,
        partials: &[PartialRead],
    ) -> CrossingScreen {
        let Some(wg) = self.state.groups.get(&resolved.key) else {
            return CrossingScreen::Active;
        };
        if partials.is_empty()
            && matches!(resolved.verdict, Verdict::Absent | Verdict::DeferredEmpty)
            && wg.screen_scratch[resolved.binding_num].get(usize::from(crossing_idx))
                == Some(&Presence::Absent)
        {
            CrossingScreen::ScreenedAbsent
        } else {
            CrossingScreen::Active
        }
    }

    /// Reports `Presence::Present` iff every crossing in a split cut was proved absent by screening.
    fn all_crossings_screened_absent(
        &self,
        resolved: &ResolvedRuleData<'a, '_>,
        crossing_count: Count,
        partials: &[PartialRead],
    ) -> Presence {
        let count = usize::from(crossing_count);
        if count > 0_usize
            && (0_usize..count).all(|idx| {
                self.crossing_screened_absent(resolved, Count::from(idx), partials)
                    == CrossingScreen::ScreenedAbsent
            })
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Checks screened-absent and shared-carry bypasses prior to entering `ScanPoint::CarryGather`.
    fn pre_gather_crossing(
        &self,
        resolved: &ResolvedRuleData<'a, '_>,
        crossing_ord: Count,
        partials: &[PartialRead],
    ) -> CrossingPreGather {
        if self.crossing_screened_absent(resolved, crossing_ord, partials)
            == CrossingScreen::ScreenedAbsent
        {
            return CrossingPreGather::Reused(CarriedInput::Empty);
        }
        let reg_out = self.owner.origins().output_of(
            &resolved.group.crossings,
            CrossingSlot {
                binding: resolved.binding_num,
                index: crossing_ord,
            },
        );
        if partials.is_empty()
            && let CrossingLookup::Registered(out_id) = reg_out
            && let Some(batch) = self.state.group_batches.get(&resolved.key)
            && let SharedCarry::Recorded(existing) =
                self.owner.origins().shared_input(batch, out_id)
        {
            return CrossingPreGather::Reused(existing);
        }
        CrossingPreGather::Gather(reg_out)
    }

    /// Advances across all crossings of a split cut one driver step at a time.
    fn drive_split_step(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        split: &mut SplitLoopState<'a, S::Table>,
        mut input: StepDriverInput<S::Table>,
        partials: &[PartialRead],
    ) -> EvalStep<Self, SplitDriver<'a>> {
        let mut this = self;
        loop {
            if split.halted == Presence::Present {
                return EvalStep {
                    next: this,
                    value: SplitDriver::Finished,
                };
            }
            let Some(crossing) = split.eval_crossings.get(usize::from(split.crossing_ord)) else {
                return EvalStep {
                    next: this,
                    value: SplitDriver::Finished,
                };
            };
            let crossing_ord = split.crossing_ord;
            let meta = CrossingMeta {
                crossing_ord,
                crossing,
                bound_keys: bound_keys_for(split.crossings, crossing_ord),
            };
            let EvalStep { next, value } = this.drive_crossing_step(
                resolved,
                &mut split.phase,
                meta,
                input,
                partials,
                &mut split.carried,
            );
            this = next;
            match value {
                CrossingDriver::EnterGather => {
                    split.in_gather = Presence::Present;
                    return EvalStep {
                        next: this,
                        value: SplitDriver::GatherSpan(Presence::Present),
                    };
                }
                CrossingDriver::EvalCut(node) => {
                    return EvalStep {
                        next: this,
                        value: SplitDriver::EvalCut(node),
                    };
                }
                CrossingDriver::Query(query) => {
                    return EvalStep {
                        next: this,
                        value: SplitDriver::Query(query),
                    };
                }
                CrossingDriver::Done(status) => {
                    split.phase = CrossingPhase::PreGather;
                    match status {
                        CrossingStatus::Halted => split.halted = Presence::Present,
                        CrossingStatus::Continue => {
                            split.crossing_ord = Count::from(
                                usize::from(split.crossing_ord).saturating_add(1_usize),
                            );
                        }
                    }
                    if split.in_gather == Presence::Present {
                        split.in_gather = Presence::Absent;
                        return EvalStep {
                            next: this,
                            value: SplitDriver::GatherSpan(Presence::Absent),
                        };
                    }
                    input = StepDriverInput::Start;
                }
            }
        }
    }

    /// Advances the single-crossing state machine one step toward completion or an external query.
    fn drive_crossing_step(
        self,
        resolved: &ResolvedRuleData<'a, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        meta: CrossingMeta<'a>,
        input: StepDriverInput<S::Table>,
        partials: &[PartialRead],
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let env = CrossingContext {
            resolved,
            meta,
            partials,
        };
        let phase = core::mem::replace(phase_slot, CrossingPhase::PreGather);
        match phase {
            CrossingPhase::PreGather => {
                match self.pre_gather_crossing(resolved, meta.crossing_ord, partials) {
                    CrossingPreGather::Reused(existing) => EvalStep {
                        next: self,
                        value: CrossingDriver::Done(stage_crossing_step(
                            meta.crossing_ord,
                            existing,
                            carried,
                        )),
                    },
                    CrossingPreGather::Gather(reg_out) => {
                        *phase_slot = CrossingPhase::ResolveBound { reg_out };
                        EvalStep {
                            next: self,
                            value: CrossingDriver::EnterGather,
                        }
                    }
                }
            }
            CrossingPhase::ResolveBound { reg_out } => {
                self.step_resolve_bound(&env, phase_slot, reg_out, carried)
            }
            CrossingPhase::WaitAncestorCut { target, cols } => self.step_wait_ancestor_cut(
                &env,
                phase_slot,
                &AncestorCutState { target, cols },
                input,
                carried,
            ),
            CrossingPhase::WaitAncestorDescendants { target, child_col } => self
                .step_wait_ancestor_descendants(
                    &env, phase_slot, target, child_col, input, carried,
                ),
            CrossingPhase::WaitDemand(resume) => {
                self.step_wait_demand(&env, phase_slot, resume, input, carried)
            }
            CrossingPhase::WaitMainCut(target) => {
                self.step_wait_main_cut(&env, &target, input, carried)
            }
        }
    }

    /// Resolves `BoundNodeView`, `NodeTable::Empty` fast path, and the crossing bound root.
    fn step_resolve_bound(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        reg_out: CrossingLookup,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let resolved = env.resolved;
        let node = match BoundNodeView::from((
            &resolved.group.bound,
            resolved.binding_num,
            env.meta.crossing.step,
        ))
        .0
        {
            Ok(node) => node,
            Err(err) => {
                return self.finish_step_err(
                    FileRefusal::Unbound(BindingRefusal::from(err.to_string())),
                    carried,
                );
            }
        };
        if env.partials.is_empty()
            && self.loop_ctx.syntax_rejected == Presence::Absent
            && self
                .state
                .groups
                .get(&resolved.key)
                .is_some_and(|wg| matches!(wg.buffers.table(node), NodeTable::Empty))
        {
            return self.finish_step_empty_gather(env, reg_out, carried);
        }
        let target = CrossingTarget {
            node,
            shape: PreparedNode::from((resolved.plan, node)).shape,
            reg_out,
        };
        if !env.partials.is_empty() {
            return self.schedule_main_cut(phase_slot, target, None);
        }
        self.start_crossing_bound(env, phase_slot, target, &env.meta.crossing.bound, carried)
    }

    /// Enters `WaitMainCut` for `target` with `key_filter` and emits `CrossingDriver::EvalCut`.
    fn schedule_main_cut(
        self,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        target: CrossingTarget<'a>,
        key_filter: Option<ColumnNodeFilter>,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        *phase_slot = CrossingPhase::WaitMainCut(WaitMainTarget {
            shape: target.shape,
            reg_out: target.reg_out,
            key_filter,
        });
        EvalStep {
            next: self,
            value: CrossingDriver::EvalCut(target.node),
        }
    }

    /// Dispatches initial crossing bound setup once `partials` are proved empty.
    fn start_crossing_bound(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        target: CrossingTarget<'a>,
        bound: &'a CrossingBound,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let resolved = env.resolved;
        match bound {
            CrossingBound::All => self.schedule_main_cut(phase_slot, target, None),
            CrossingBound::BelowAncestorDomain(domain_step) => {
                let domain_node = match BoundNodeView::from((
                    &resolved.group.bound,
                    resolved.binding_num,
                    *domain_step,
                ))
                .0
                {
                    Ok(dn) => dn,
                    Err(err) => {
                        return self.finish_step_err(
                            FileRefusal::Unbound(BindingRefusal::from(err.to_string())),
                            carried,
                        );
                    }
                };
                let Some(cols) = self.ancestor_step_columns(resolved, domain_node, target.shape)
                else {
                    return self.schedule_main_cut(phase_slot, target, None);
                };
                *phase_slot = CrossingPhase::WaitAncestorCut { target, cols };
                EvalStep {
                    next: self,
                    value: CrossingDriver::EvalCut(domain_node),
                }
            }
            CrossingBound::KeyedBy { column, nodes } => self.descend_demand(
                env,
                phase_slot,
                DemandDescentCtx {
                    target,
                    top: BoundTop::Keyed(*column),
                    stack: Vec::new(),
                },
                nodes,
                carried,
            ),
            CrossingBound::Reachable(nodes) => {
                let NodeColumnLookup::Found(id_col) = self
                    .owner
                    .origins()
                    .find_node_column(target.shape, NodeColumnRole::Id)
                else {
                    return self.schedule_main_cut(phase_slot, target, None);
                };
                self.descend_demand(
                    env,
                    phase_slot,
                    DemandDescentCtx {
                        target,
                        top: BoundTop::Reachable(id_col),
                        stack: Vec::new(),
                    },
                    nodes,
                    carried,
                )
            }
        }
    }

    /// Finds the ancestor `Id` column and crossing `Child` (or fallback column `1`) when present.
    fn ancestor_step_columns(
        &self,
        resolved: &ResolvedRuleData<'a, '_>,
        domain_node: PlanNodeId,
        crossing_shape: &Shape,
    ) -> Option<AncestorColumns> {
        let domain_shape = PreparedNode::from((resolved.plan, domain_node)).shape;
        let NodeColumnLookup::Found(id) = self
            .owner
            .origins()
            .find_node_column(domain_shape, NodeColumnRole::Id)
        else {
            return None;
        };
        let child = match self
            .owner
            .origins()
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

    /// Processes the materialized ancestor domain cut and asks `RuleDispatchService` for descendants.
    fn step_wait_ancestor_cut(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        ancestor: &AncestorCutState<'a>,
        input: StepDriverInput<S::Table>,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let cut_step = match input {
            StepDriverInput::Cut(Ok(step)) => step,
            StepDriverInput::Cut(Err(err)) => return self.finish_step_err(err, carried),
            StepDriverInput::Start | StepDriverInput::Words(_) | StepDriverInput::Positions(_) => {
                return self.finish_step_err(unbound_target_refusal(), carried);
            }
        };
        let MaterializedCut { table, rows } = match cut_step {
            CutStep::Materialized(cut)
                if usize::from(cut.rows) > 0_usize && env.partials.is_empty() =>
            {
                cut
            }
            CutStep::Materialized(_) | CutStep::Empty => {
                if env.partials.is_empty() {
                    return self.finish_step_empty_gather(env, ancestor.target.reg_out, carried);
                }
                return self.schedule_main_cut(phase_slot, ancestor.target, None);
            }
        };
        let limit = self
            .owner
            .origins()
            .extent_limit(env.resolved.tree, NodeExtent::Embedded);
        let seeds = match self.state.groups.get_mut(&env.resolved.key) {
            Some(wg) => {
                let mut writes = wg.buffers.writes();
                <Owner::Origins as CrossingOriginsServicePort>::Tables::from((
                    self.owner.origins(),
                    self.state.reader_store,
                    &mut writes,
                ))
                .extract_filtered_node_ids(
                    &table,
                    rows,
                    ancestor.cols.id,
                    &[],
                    limit,
                )
            }
            None => return self.finish_step_err(unbound_target_refusal(), carried),
        };
        *phase_slot = CrossingPhase::WaitAncestorDescendants {
            target: ancestor.target,
            child_col: ancestor.cols.child,
        };
        EvalStep {
            next: self,
            value: CrossingDriver::Query(CrossingQuery::Descendants { limit, seeds }),
        }
    }

    /// Resolves `BelowAncestorDomain` filter after receiving descendant positions.
    fn step_wait_ancestor_descendants(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        target: CrossingTarget<'a>,
        child_col: ColumnNumber,
        input: StepDriverInput<S::Table>,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let descendants = match input {
            StepDriverInput::Positions(pos) => pos,
            StepDriverInput::Start | StepDriverInput::Cut(_) | StepDriverInput::Words(_) => {
                return self.finish_step_err(unbound_target_refusal(), carried);
            }
        };
        if descendants.is_empty() {
            return self.finish_step_empty_gather(env, target.reg_out, carried);
        }
        self.schedule_main_cut(
            phase_slot,
            target,
            Some(ColumnNodeFilter {
                column: child_col,
                nodes: descendants,
            }),
        )
    }

    /// Descends iteratively into a [`NodeDemand`] node until needing an external cut or returning.
    fn descend_demand(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        mut ctx: DemandDescentCtx<'a>,
        mut demand: &'a NodeDemand,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        loop {
            match demand {
                NodeDemand::Column { step, column, keys } => {
                    let step_node = match BoundNodeView::from((
                        &env.resolved.group.bound,
                        env.resolved.binding_num,
                        *step,
                    ))
                    .0
                    {
                        Ok(n) => n,
                        Err(err) => {
                            return self.finish_step_err(
                                FileRefusal::Unbound(BindingRefusal::from(err.to_string())),
                                carried,
                            );
                        }
                    };
                    *phase_slot = CrossingPhase::WaitDemand(DemandResume {
                        ctx,
                        wait: DemandWait::ColumnCut {
                            column: *column,
                            keys,
                        },
                    });
                    return EvalStep {
                        next: self,
                        value: CrossingDriver::EvalCut(step_node),
                    };
                }
                NodeDemand::Children(inner, extent) => {
                    ctx.stack.push(DemandFrame::Children(*extent));
                    demand = inner;
                }
                NodeDemand::Below(inner, extent) => {
                    ctx.stack.push(DemandFrame::Below(*extent));
                    demand = inner;
                }
                NodeDemand::Above(inner, extent) => {
                    ctx.stack.push(DemandFrame::Above(*extent));
                    demand = inner;
                }
                NodeDemand::Union(parts) => match parts.split_first() {
                    Some((first, rest)) => {
                        ctx.stack.push(DemandFrame::Union {
                            rest,
                            acc: Vec::new(),
                        });
                        demand = first;
                    }
                    None => {
                        return self.bubble_demand_positions(
                            env,
                            phase_slot,
                            ctx,
                            Vec::new(),
                            carried,
                        );
                    }
                },
            }
        }
    }

    /// Resumes an active `NodeDemand` leaf or traversal step with external input.
    fn step_wait_demand(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        resume: DemandResume<'a, S::Table>,
        input: StepDriverInput<S::Table>,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        match resume.wait {
            DemandWait::ColumnCut { column, keys } => {
                let cut_step = match input {
                    StepDriverInput::Cut(Ok(step)) => step,
                    StepDriverInput::Cut(Err(err)) => return self.finish_step_err(err, carried),
                    StepDriverInput::Start
                    | StepDriverInput::Words(_)
                    | StepDriverInput::Positions(_) => {
                        return self.finish_step_err(unbound_target_refusal(), carried);
                    }
                };
                let MaterializedCut { table, rows } = match cut_step {
                    CutStep::Materialized(cut)
                        if usize::from(cut.rows) > 0_usize && env.partials.is_empty() =>
                    {
                        cut
                    }
                    CutStep::Materialized(_) | CutStep::Empty => {
                        return self.bubble_demand_positions(
                            env,
                            phase_slot,
                            resume.ctx,
                            Vec::new(),
                            carried,
                        );
                    }
                };
                *phase_slot = CrossingPhase::WaitDemand(DemandResume {
                    ctx: resume.ctx,
                    wait: DemandWait::ColumnWords {
                        table,
                        rows,
                        column,
                    },
                });
                EvalStep {
                    next: self,
                    value: CrossingDriver::Query(CrossingQuery::FindWords(keys)),
                }
            }
            DemandWait::ColumnWords {
                table,
                rows,
                column,
            } => {
                let key_words = match input {
                    StepDriverInput::Words(Some(words)) => words,
                    StepDriverInput::Words(None) => {
                        return self.bubble_demand_positions(
                            env,
                            phase_slot,
                            resume.ctx,
                            Vec::new(),
                            carried,
                        );
                    }
                    StepDriverInput::Start
                    | StepDriverInput::Cut(_)
                    | StepDriverInput::Positions(_) => {
                        return self.finish_step_err(unbound_target_refusal(), carried);
                    }
                };
                let limit = self
                    .owner
                    .origins()
                    .extent_limit(env.resolved.tree, NodeExtent::Embedded);
                let ids = match self.state.groups.get_mut(&env.resolved.key) {
                    Some(wg) => {
                        let mut writes = wg.buffers.writes();
                        <Owner::Origins as CrossingOriginsServicePort>::Tables::from((
                            self.owner.origins(),
                            self.state.reader_store,
                            &mut writes,
                        ))
                        .extract_filtered_node_ids(&table, rows, column, &key_words, limit)
                    }
                    None => return self.finish_step_err(unbound_target_refusal(), carried),
                };
                self.bubble_demand_positions(env, phase_slot, resume.ctx, ids, carried)
            }
            DemandWait::Positions => {
                let positions = match input {
                    StepDriverInput::Positions(pos) => pos,
                    StepDriverInput::Start
                    | StepDriverInput::Cut(_)
                    | StepDriverInput::Words(_) => {
                        return self.finish_step_err(unbound_target_refusal(), carried);
                    }
                };
                self.bubble_demand_positions(env, phase_slot, resume.ctx, positions, carried)
            }
        }
    }

    /// Unwinds the `NodeDemand` stack with completed positions until suspending or emitting `main_node`.
    fn bubble_demand_positions(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        mut ctx: DemandDescentCtx<'a>,
        mut current: Vec<Position>,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        loop {
            current = sort_unique_positions(current);
            let Some(frame) = ctx.stack.pop() else {
                return self.finish_bound_top(env, phase_slot, &ctx, current, carried);
            };
            match frame {
                DemandFrame::Children(extent) | DemandFrame::Below(extent) => {
                    if !env.partials.is_empty() || current.is_empty() {
                        current = Vec::new();
                    } else {
                        let limit = self.owner.origins().extent_limit(env.resolved.tree, extent);
                        let query = match frame {
                            DemandFrame::Children(_) => CrossingQuery::Children {
                                limit,
                                parents: current,
                            },
                            DemandFrame::Below(_)
                            | DemandFrame::Above(_)
                            | DemandFrame::Union { .. } => CrossingQuery::Descendants {
                                limit,
                                seeds: current,
                            },
                        };
                        *phase_slot = CrossingPhase::WaitDemand(DemandResume {
                            ctx,
                            wait: DemandWait::Positions,
                        });
                        return EvalStep {
                            next: self,
                            value: CrossingDriver::Query(query),
                        };
                    }
                }
                DemandFrame::Above(extent) => {
                    if !env.partials.is_empty() || current.is_empty() {
                        current = Vec::new();
                    } else {
                        let limit = self.owner.origins().extent_limit(env.resolved.tree, extent);
                        current =
                            self.owner
                                .origins()
                                .ancestors_of(env.resolved.tree, &current, limit);
                    }
                }
                DemandFrame::Union { rest, mut acc } => {
                    if env.partials.is_empty() {
                        acc.extend(current);
                        if let Some((next_part, remaining)) = rest.split_first() {
                            ctx.stack.push(DemandFrame::Union {
                                rest: remaining,
                                acc,
                            });
                            return self.descend_demand(env, phase_slot, ctx, next_part, carried);
                        }
                        current = acc;
                    } else {
                        current = Vec::new();
                    }
                }
            }
        }
    }

    /// Resolves the outer `KeyedBy` or `Reachable` filter once all inner `NodeDemand` frames complete.
    fn finish_bound_top(
        self,
        env: &CrossingContext<'a, '_, '_>,
        phase_slot: &mut CrossingPhase<'a, S::Table>,
        ctx: &DemandDescentCtx<'a>,
        current: Vec<Position>,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let column = match ctx.top {
            BoundTop::Keyed(col) | BoundTop::Reachable(col) => col,
        };
        if !env.partials.is_empty() {
            return self.schedule_main_cut(phase_slot, ctx.target, None);
        }
        if current.is_empty() {
            return self.finish_step_empty_gather(env, ctx.target.reg_out, carried);
        }
        self.schedule_main_cut(
            phase_slot,
            ctx.target,
            Some(ColumnNodeFilter {
                column,
                nodes: current,
            }),
        )
    }

    /// Stages the materialized main crossing step or propagates its evaluation refusal.
    fn step_wait_main_cut(
        self,
        env: &CrossingContext<'a, '_, '_>,
        wait: &WaitMainTarget<'a>,
        input: StepDriverInput<S::Table>,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let eval_res = match input {
            StepDriverInput::Cut(res) => res,
            StepDriverInput::Start | StepDriverInput::Words(_) | StepDriverInput::Positions(_) => {
                Err(unbound_target_refusal())
            }
        };
        let cut_step = match eval_res {
            Ok(step) => step,
            Err(err) => return self.finish_step_err(err, carried),
        };
        let MaterializedCut { table, rows } = match cut_step {
            CutStep::Materialized(cut) if usize::from(cut.rows) > 0_usize => cut,
            CutStep::Materialized(_) | CutStep::Empty => {
                return self.finish_step_empty_gather(env, wait.reg_out, carried);
            }
        };
        let gathered = if env.partials.is_empty() {
            let active_key_filter = match &wait.key_filter {
                Some(ColumnNodeFilter { column, nodes }) => {
                    CrossingKeyFilter::Nodes(NodeKeyFilter {
                        column: *column,
                        allowed: nodes.as_slice(),
                    })
                }
                None => CrossingKeyFilter::None,
            };
            match self.state.groups.get_mut(&env.resolved.key) {
                Some(wg) => {
                    let mut writes = wg.buffers.writes();
                    let filtered = <Owner::Origins as CrossingOriginsServicePort>::Tables::from((
                        self.owner.origins(),
                        self.state.reader_store,
                        &mut writes,
                    ))
                    .filter_crossing_table(
                        wait.shape,
                        table,
                        rows,
                        active_key_filter,
                        env.meta.bound_keys,
                    );
                    match filtered {
                        CrossingFilterOutcome::Empty => None,
                        CrossingFilterOutcome::Matched(entry) => Some(entry),
                    }
                }
                None => return self.finish_step_err(unbound_target_refusal(), carried),
            }
        } else {
            Some(FilteredCrossing {
                table,
                rows,
                ownership: CarryTableOwnership::Borrowed,
            })
        };
        let CarryStageStep {
            next,
            input: staged,
        } = self.record_gathered_crossing(
            env.resolved.key,
            env.meta.crossing,
            wait.reg_out,
            gathered,
            env.partials,
        );
        EvalStep {
            next,
            value: CrossingDriver::Done(stage_crossing_step(
                env.meta.crossing_ord,
                staged,
                carried,
            )),
        }
    }

    /// Stages one empty crossing result inside `CarryGather` and finishes the current step.
    fn finish_step_empty_gather(
        self,
        env: &CrossingContext<'a, '_, '_>,
        reg_out: CrossingLookup,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        let CarryStageStep {
            next,
            input: staged,
        } = self.record_gathered_crossing(
            env.resolved.key,
            env.meta.crossing,
            reg_out,
            None,
            env.partials,
        );
        EvalStep {
            next,
            value: CrossingDriver::Done(stage_crossing_step(
                env.meta.crossing_ord,
                staged,
                carried,
            )),
        }
    }

    /// Records a crossing refusal on `carried`, closes worker buffers, and halts the split cut.
    fn finish_step_err(
        self,
        refusal: FileRefusal,
        carried: &mut SplitCarryState,
    ) -> EvalStep<Self, CrossingDriver<'a>> {
        carried.error = Some(refusal);
        for wg in self.state.groups.values_mut() {
            *self.state.counters += wg.buffers.counts();
            wg.buffers.ended();
            wg.buffers.request_ended();
        }
        EvalStep {
            next: self,
            value: CrossingDriver::Done(CrossingStatus::Halted),
        }
    }

    /// Stages one gathered crossing result (or records a shared empty) and returns the carried input.
    fn record_gathered_crossing(
        self,
        key: GroupKey,
        crossing: &Crossing,
        reg_out: CrossingLookup,
        gathered: Option<FilteredCrossing<S::Table>>,
        partials: &[PartialRead],
    ) -> CarryStageStep<Self> {
        let batch = self.state.group_batches.entry(key).or_default();
        let input = if let Some(FilteredCrossing {
            table,
            rows: rc,
            ownership,
        }) = gathered
        {
            let restriction = if partials.is_empty() {
                CarryRestriction::Unrestricted
            } else {
                CarryRestriction::Restricted
            };
            self.owner.origins().stage_entry(
                batch,
                StageCarry {
                    output: reg_out,
                    restriction,
                    table,
                    row_count: rc,
                    retained: &crossing.columns.0,
                    ownership,
                },
                self.state.next_block,
            )
        } else {
            if partials.is_empty()
                && let CrossingLookup::Registered(out_id) = reg_out
            {
                self.owner.origins().record_shared_empty(batch, out_id);
            }
            CarriedInput::Empty
        };
        CarryStageStep { next: self, input }
    }
}

/// Shared read-only context passed across `RuleDispatchTurnWriter` crossing step helpers.
struct CrossingContext<'a, 'r, 'p> {
    /// Resolved rule group, binding, and tree metadata.
    resolved: &'p ResolvedRuleData<'a, 'r>,
    /// Active crossing step metadata.
    meta: CrossingMeta<'a>,
    /// Accumulated rule partial reads.
    partials: &'p [PartialRead],
}

/// Payload bundled into [`RuleDispatchTurnWriter::step_wait_ancestor_cut`].
struct AncestorCutState<'a> {
    /// Main crossing plan node target.
    target: CrossingTarget<'a>,
    /// Resolved ancestor ID and crossing child column ordinals.
    cols: AncestorColumns,
}

/// Records `input` into `carried.inputs` and returns [`CrossingStatus::Continue`].
fn stage_crossing_step(
    crossing_ord: Count,
    input: CarriedInput,
    carried: &mut SplitCarryState,
) -> CrossingStatus {
    push_carried_input(
        &mut carried.inputs,
        crossing_ord,
        carried.crossing_count,
        input,
    );
    CrossingStatus::Continue
}

/// Context carried down iterative `NodeDemand` traversal without nested tuples.
struct DemandDescentCtx<'a> {
    /// Main crossing plan node target awaiting the resolved bound.
    target: CrossingTarget<'a>,
    /// Outer bound consumer (`KeyedBy` or `Reachable`).
    top: BoundTop,
    /// Active parent demand frames.
    stack: Vec<DemandFrame<'a>>,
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
