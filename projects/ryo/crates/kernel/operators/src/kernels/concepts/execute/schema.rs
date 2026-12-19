//! Pull-planning schemas and resumable kernel state for operator dispatch.
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::keyed::schema::{PairProbePhase, PendingAnti, PendingPairFrame};
use crate::kernels::types::{Evaluation, KernelOutcome};
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::concepts::paired_columns::schema::WrittenStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::{AntijoinArguments, RenderSyntaxArguments, SelectArguments};
use crate::prepare::types::BoundNode;
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::CountAmount;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};

/// The next transition of the standard pull loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullRequest {
    /// Request the input that may reuse a frame gate reader.
    Primary(SourceOrdinal),
    /// Open the indicated source in the next stack slot.
    Standard(SourceOrdinal),
    /// All required inputs have been read.
    Ready,
}

/// High-level execution route chosen for one bound operator call.
pub(crate) enum KernelDispatch<'a> {
    /// Pass-through or freshly materialized base relation.
    Base,
    /// Ordered paired join (`AsOf` or `OrderedMatch`) sharing frame slot lifetimes.
    Paired,
    /// Selection, projection, or seeded closure join.
    Select(&'a SelectArguments),
    /// Antijoin with optional keyed right-producer probing.
    Antijoin(&'a AntijoinArguments),
    /// Instrumented syntax rendering over the primary input.
    RenderSyntax(&'a RenderSyntaxArguments),
    /// Two-or-more-input deduplicating union.
    Union,
    /// Standard pull-loop operator and the ordinal of its primary input, if any.
    Standard(Option<SourceOrdinal>),
}

/// Route one bound operator call to its execution path without wildcard matching.
impl<'a> TryFrom<&'a Call> for KernelDispatch<'a> {
    type Error = OperatorFault;
    fn try_from(call: &'a Call) -> Result<Self, Self::Error> {
        Ok(match call {
            Call::Base(_) => Self::Base,
            Call::AsOf(_) | Call::OrderedMatch(_) => Self::Paired,
            Call::Select(args) => Self::Select(args),
            Call::Antijoin(args) => Self::Antijoin(args),
            Call::RenderSyntax(args) => Self::RenderSyntax(args),
            Call::Union(_) => Self::Union,
            Call::Rows(_) | Call::Worklist(_) => Self::Standard(None),
            Call::Intersection(args) | Call::Difference(args) => Self::Standard(Some(
                WrittenStep::try_from((&args.written_inputs, args.left))?.ordinal,
            )),
            Call::SubtreeClass(_)
            | Call::OrderedDfs(_)
            | Call::Axis(_)
            | Call::Capture(_)
            | Call::Closure(_)
            | Call::Cycles(_)
            | Call::Extend(_)
            | Call::FitsRendered(_)
            | Call::Follow(_)
            | Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMax(_)
            | Call::GroupMin(_)
            | Call::GroupOrdinal(_)
            | Call::Order(_)
            | Call::Prefixes(_)
            | Call::Project(_)
            | Call::Rank(_)
            | Call::Replace(_)
            | Call::SourceMatches(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Words(_) => Self::Standard(Some(0.into())),
        })
    }
}

/// Result of one non-recursive step of kernel execution.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(crate) enum KernelProgress {
    /// The operator finished and published its output.
    Done,
    /// Upstream `PlanNodeId` must be evaluated by `RunDriverServicePort::run` before resuming.
    NeedNode(PlanNodeId),
}

/// Whether the pre-opened primary reader has already been counted in `run.rows_in`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrimaryCount {
    /// Not yet counted.
    Pending,
    /// Already counted once.
    Counted,
}

/// Current stage of an antijoin's iterative keyed right-producer probe.
pub enum AntiPhase<'a, S>
where
    S: Tables,
{
    /// Still descending into nested right producers starting from `(owner, args)`.
    Probe {
        /// Current antijoin node whose right producer is being inspected.
        owner: PlanNodeId,
        /// Arguments of `owner`.
        args: &'a AntijoinArguments,
    },
    /// Unwinding pending outer frames with an optional restricted right table.
    Unwind {
        /// Current resolved right table, if restricted probing succeeded.
        current: Option<S::Table>,
    },
}

/// Heap-boxed resumable state for rare two-source `Call::Select` keyed partner pushdown, keeping
/// the stack-resident `KernelState` compact across the 99.9% of steps that never probe.
pub(crate) struct PairProbeState<'a, S>
where
    S: Tables,
{
    /// Active keyed partner pushdown phase for two-source `Call::Select`.
    pub phase: Option<PairProbePhase<'a, S>>,
    /// Pending derived `Select`/`Antijoin` frames during two-source `Select` keyed pushdown.
    pub stack: Vec<PendingPairFrame<'a, S>>,
}

/// Whether `run.primary_reader` was opened via a bucketed native scan.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrimaryBucket {
    /// Opened without a native bucket prefilter.
    Unbucketed,
    /// Opened via `select_bucket` on the given logical column.
    Bucketed(ColumnNumber),
}

impl From<PrimaryBucket> for Option<ColumnNumber> {
    fn from(value: PrimaryBucket) -> Self {
        match value {
            PrimaryBucket::Unbucketed => None,
            PrimaryBucket::Bucketed(col) => Some(col),
        }
    }
}

/// Optional lazily-allocated keyed partner pushdown slot for two-source `Call::Select`.
pub(crate) enum PairProbeSlot<'a, S>
where
    S: Tables,
{
    /// No keyed partner pushdown active.
    Idle,
    /// Active keyed partner pushdown state machine.
    Active(Box<PairProbeState<'a, S>>),
}

/// Resumable state for a two-source `Call::Select` across `NeedNode` suspensions.
pub(crate) struct SelectPairState<'a, S>
where
    S: Tables,
{
    /// Chosen partner ordinal latched for the remainder of this `Select` step.
    pub partner: SourceOrdinal,
    /// Bucket prefilter state of `run.primary_reader`.
    pub primary_bucket: PrimaryBucket,
    /// Lazily allocated keyed partner pushdown state for heavy partner subgraphs.
    pub probe: PairProbeSlot<'a, S>,
}

/// Open or closed instrumentation span for an antijoin right-producer probe.
pub(crate) enum ProbeSpan<Span> {
    /// No active probe span.
    Closed,
    /// Active `ANTI_PROBE` span that must be closed on completion or abort.
    Open(Span),
}

/// Resumable state for an active `Call::Antijoin` right-producer probe.
pub(crate) struct AntiProbeState<'a, S, Span>
where
    S: Tables,
{
    /// Active `ANTI_PROBE` instrumentation span closed on completion or abort.
    pub span: ProbeSpan<Span>,
    /// Active antijoin probe or unwind stage.
    pub phase: AntiPhase<'a, S>,
    /// Pending outer antijoin frames awaiting unwind (released on completion or abort).
    pub stack: Vec<PendingAnti<'a, S>>,
}

/// Operator-specific resumable state held across `NeedNode` suspensions.
pub(crate) enum KernelMode<'a, S, Span>
where
    S: Tables,
{
    /// Initial state before an operator attaches resumable state.
    Idle,
    /// Retained traversal plan across suspension for missing axis inputs.
    Axis(AxisPlan),
    /// Resumable state for two-source `Call::Select`.
    SelectPair(SelectPairState<'a, S>),
    /// Active antijoin probe state once the left input is confirmed non-empty.
    Antijoin(AntiProbeState<'a, S, Span>),
    /// Next unchecked input ordinal when resuming an N-ary `Call::Union`.
    Union {
        /// Next input ordinal to inspect for missing upstream nodes.
        next: usize,
    },
}

/// Resumable state held across `NeedNode` suspensions of one `KernelsServicePort::kernel` call.
pub(crate) struct KernelState<'a, S, Span>
where
    S: Tables,
{
    /// Whether `run.primary_reader` has been accounted for in `run.rows_in`.
    pub primary_counted: PrimaryCount,
    /// Operator-specific resumable state.
    pub mode: KernelMode<'a, S, Span>,
}

/// Result of advancing a two-source `Select` keyed partner pushdown state machine.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(in crate::kernels) enum PairProbeOutcome<T> {
    /// Suspended awaiting upstream node execution.
    NeedNode(PlanNodeId),
    /// Completed with a restricted owned partner table.
    Restricted(T),
    /// Partner could not be restricted; fall back to standard pull.
    Fallback,
}

/// Outcome of resolving a two-source `Select` partner reader.
pub(in crate::kernels) enum PairPartner<'r, Store>
where
    Store: Tables + 'r,
{
    /// Partner reader is ready with an optional pre-bucketed column.
    Ready {
        /// Opened partner reader.
        reader: Store::Reader<'r>,
        /// Optional bucketed column ordinal on the partner reader.
        bucket: Option<ColumnNumber>,
    },
    /// Evaluation must suspend or finish immediately.
    Suspend(KernelProgress),
}

/// Descent inputs shared by `descend_pair_anti` and `descend_pair_select`.
pub(in crate::kernels) struct PairDescent<'r, S>
where
    S: Tables,
{
    /// Target derived node ID.
    pub(in crate::kernels) target_id: PlanNodeId,
    /// Bound target node metadata.
    pub(in crate::kernels) target_node: &'r BoundNode,
    /// Output column on `target_node` restricted to `keys`.
    pub(in crate::kernels) target_col: ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    pub(in crate::kernels) keys: S::DistinctKeys,
    /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
    pub(in crate::kernels) policy: NullKeyPolicy,
}

/// Descent inputs for `descend_partition_subgraph`.
pub(in crate::kernels) struct SubgraphDescent<S>
where
    S: Tables,
{
    /// Output node ID of the closed partition-keyed subgraph.
    pub(in crate::kernels) target_id: PlanNodeId,
    /// Output column on `target_id` restricted to `keys`.
    pub(in crate::kernels) target_col: ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    pub(in crate::kernels) keys: S::DistinctKeys,
    /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
    pub(in crate::kernels) policy: NullKeyPolicy,
}

/// Metadata identifying one unwinding restricted two-source select frame.
#[derive(Clone, Copy)]
pub(in crate::kernels) struct RestrictedSelectFrame<'r> {
    /// Plan node ID of this derived select.
    pub(in crate::kernels) id: PlanNodeId,
    /// Bound node of this derived select.
    pub(in crate::kernels) node: &'r BoundNode,
    /// Authored arguments of this derived select.
    pub(in crate::kernels) args: &'r SelectArguments,
    /// Companion input ordinal to resolve next.
    pub(in crate::kernels) other_source: SourceOrdinal,
}

/// Transfer a replacement kernel's table to the driver. An absent result cannot be published.
impl<T> From<(CountAmount, NodeTable<T>)> for KernelOutcome<T> {
    fn from((rows_in, result): (CountAmount, NodeTable<T>)) -> Self {
        let (answer, output) = match result {
            NodeTable::Absent => (Err(OperatorFault::NotRun), NodeTable::Absent),
            NodeTable::Empty => (Ok(()), NodeTable::Empty),
            NodeTable::Materialized(table) => {
                (Ok(()), NodeTable::Materialized(TableHandle::Owned(table)))
            }
        };
        Self {
            answer,
            rows_in,
            output,
        }
    }
}

impl<T> From<OperatorFault> for KernelOutcome<T> {
    fn from(fault: OperatorFault) -> Self {
        Self {
            answer: Err(fault),
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        }
    }
}

impl<D, S: Tables, P, R> Debug for Evaluation<'_, D, S, P, R> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Evaluation))
            .field(stringify!(node), &self.node)
            .finish_non_exhaustive()
    }
}

impl<S: Tables> Debug for AntiPhase<'_, S>
where
    S::Table: Debug,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Probe { owner, args } => f
                .debug_struct("Probe")
                .field("owner", owner)
                .field("args", &std::ptr::from_ref(*args))
                .finish(),
            Self::Unwind { current } => f.debug_tuple("Unwind").field(current).finish(),
        }
    }
}
