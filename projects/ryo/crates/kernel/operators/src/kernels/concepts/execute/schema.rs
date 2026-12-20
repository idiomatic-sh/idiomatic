//! Pull-planning schemas and resumable kernel state for operator dispatch.
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::keyed::schema::{
    PairProbePhase, PendingAnti, PendingAntiStack, PendingPairFrame,
};
use crate::kernels::types::{Evaluation, KernelOutcome};
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::concepts::paired_columns::schema::WrittenStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::{AntijoinArguments, RenderSyntaxArguments, SelectArguments};
use crate::prepare::types::BoundNode;
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use core::ops::Deref;
use core::ops::DerefMut;
use instrumentation::{CountAmount, Instruments};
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

/// Borrowed optional primary table reader stored inside a standard execution session.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct PrimaryReader<'a, R>(pub(crate) Option<&'a R>);

impl<'a, R> Deref for PrimaryReader<'a, R> {
    type Target = Option<&'a R>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'a, R> From<Option<&'a R>> for PrimaryReader<'a, R> {
    fn from(value: Option<&'a R>) -> Self {
        Self(value)
    }
}

/// Fixed-capacity stack of optional extra table readers stored inside a standard execution session.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct ExtraReaders<R>(pub(crate) [Option<R>; 3]);

impl<R> Deref for ExtraReaders<R> {
    type Target = [Option<R>; 3];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<R> DerefMut for ExtraReaders<R> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<R> From<[Option<R>; 3]> for ExtraReaders<R> {
    fn from(value: [Option<R>; 3]) -> Self {
        Self(value)
    }
}

/// Whether an execution step can proceed immediately or must await an upstream node.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(in crate::kernels) enum ExecuteNodeDemand {
    /// No upstream node is missing.
    Ready,
    /// Upstream `PlanNodeId` must run before resuming.
    NeedNode(PlanNodeId),
}

/// Whether a non-empty primary input is ready or execution must suspend/finish.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(in crate::kernels) enum PrimaryReadiness {
    /// Non-empty primary reader is open and counted.
    Ready,
    /// Execution must either request an upstream node or publish an empty result.
    Suspended(KernelProgress),
}

/// Opened table readers pulled together for all inputs of an owner node.
#[repr(transparent)]
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(in crate::kernels) struct PulledReaders<R>(pub(in crate::kernels) Vec<R>);

impl<R> Default for PulledReaders<R> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<R> Deref for PulledReaders<R> {
    type Target = Vec<R>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<R> DerefMut for PulledReaders<R> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<R> AsRef<[R]> for PulledReaders<R> {
    fn as_ref(&self) -> &[R] {
        &self.0
    }
}

impl<R> From<Vec<R>> for PulledReaders<R> {
    fn from(value: Vec<R>) -> Self {
        Self(value)
    }
}

/// Optional restricted temporary table produced by keyed probing or partition entry execution.
#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
pub(crate) enum RestrictedTable<T> {
    /// No restricted table was produced (unbounded / empty / fallback).
    Absent,
    /// Restricted owned table produced by keyed execution.
    Present(T),
}

/// Optional pre-bucketed column ordinals for a two-source select pair.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PairBuckets(pub(crate) [Option<ColumnNumber>; 2]);

impl From<[Option<ColumnNumber>; 2]> for PairBuckets {
    fn from(value: [Option<ColumnNumber>; 2]) -> Self {
        Self(value)
    }
}

/// Borrowed companion table for a restricted derived two-source select.
pub(in crate::kernels) enum PartnerTableRef<'a, T> {
    /// Companion input was not restricted and must be pulled from the full source.
    FullSource,
    /// Companion input was already restricted into this owned table.
    Restricted(&'a T),
}

/// Result of unwinding a single pending derived pair frame.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(in crate::kernels) enum PairUnwindStep<T> {
    /// Frame unwound into `probe.phase`; continue the unwind loop.
    Continue,
    /// Unwind loop terminated with a final outcome or upstream suspension.
    Resolved(PairProbeOutcome<T>),
}

/// Resumable state held across `NeedNode` suspensions of one `KernelsServicePort::kernel` call.
pub(crate) struct KernelState<'a, S, I>
where
    S: Tables,
    I: Instruments,
{
    /// Retain the same projection across suspension for missing axis inputs.
    pub axis_plan: Option<AxisPlan>,
    /// Retain the chosen partner/first ordinal across `NeedNode` suspensions so filling one input
    /// never flips the pair order after `run.primary_reader` is already open.
    pub pair_ordinal: Option<SourceOrdinal>,
    /// Whether `run.primary_reader` has been accounted for in `run.rows_in`.
    pub primary_counted: PrimaryCount,
    /// Logical column already bucket-filtered on `run.primary_reader` when opened via `select_bucket`.
    pub primary_bucket: Option<ColumnNumber>,
    /// Active `ANTI_PROBE` instrumentation span when probing an antijoin's right side.
    pub probe_span: Option<I::Start>,
    /// Active antijoin probe stage once the left input is confirmed non-empty.
    pub anti_phase: Option<AntiPhase<'a, S>>,
    /// Next unchecked input ordinal when resuming an N-ary `Call::Union` after `NeedNode`.
    pub union_next: usize,
    /// Pending outer antijoin frames awaiting unwind (released on completion or abort).
    pub anti_stack: PendingAntiStack<PendingAnti<'a, S>>,
    /// Lazily allocated keyed partner pushdown state for heavy two-source `Call::Select` steps.
    pub pair_probe: Option<Box<PairProbeState<'a, S>>>,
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
