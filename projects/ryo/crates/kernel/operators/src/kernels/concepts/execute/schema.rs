//! Pull-planning schemas and resumable kernel state for operator dispatch.
use crate::kernels::concepts::keyed::schema::{PairProbePhase, PendingAnti, PendingPairFrame};
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::render_syntax::item::RenderSyntaxArguments;
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::prepare::concepts::steps::types::PlanNodeId;
use ryo_table::Tables;

/// Whether a requested input pull may reuse the pre-opened frame gate reader.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PullKind {
    /// Reuse `run.primary_reader` when available.
    Primary,
    /// Pull directly into a fresh handle slot.
    Standard,
}

/// One input pull demanded by a standard operator.
#[derive(Clone, Copy)]
pub(crate) struct PullRequest {
    /// Input ordinal on the current node.
    pub ordinal: SourceOrdinal,
    /// Whether the pre-opened frame gate reader can satisfy this pull.
    pub kind: PullKind,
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
    /// Standard pull-loop operator executed by `run_standard`.
    Standard,
}

/// Result of one non-recursive step of kernel execution.
pub(crate) enum KernelProgress {
    /// The operator finished and published its output.
    Done,
    /// Upstream `PlanNodeId` must be evaluated by `Run::run` before resuming.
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

/// Whether a select input reader backs a retained frame/relation table or a step-ephemeral table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrimaryOwnership {
    /// Table belongs to an upstream node frame or shared relation.
    Retained,
    /// Table was materialized solely for this step (native probe, bucket scan, or restricted join).
    Ephemeral,
}

/// Current stage of an antijoin's iterative keyed right-producer probe.
pub(crate) enum AntiPhase<'a, S>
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

/// Resumable state held across `NeedNode` suspensions of one `Kernels::kernel` call.
pub(crate) struct KernelState<'a, S, Span>
where
    S: Tables,
{
    /// Whether `run.primary_reader` has been accounted for in `run.rows_in`.
    pub primary_counted: PrimaryCount,
    /// Logical column already bucket-filtered on `run.primary_reader` when opened via `select_bucket`.
    pub primary_bucket: Option<ryo_table::ColumnNumber>,
    /// Whether `run.primary_reader` was materialized solely for this step (survives `NeedNode`).
    pub primary_ownership: PrimaryOwnership,
    /// Active `ANTI_PROBE` instrumentation span when probing an antijoin's right side.
    pub probe_span: Option<Span>,
    /// Active antijoin probe stage once the left input is confirmed non-empty.
    pub anti_phase: Option<AntiPhase<'a, S>>,
    /// Next unchecked input ordinal when resuming an N-ary `Call::Union` after `NeedNode`.
    pub union_next: usize,
    /// Pending outer antijoin frames awaiting unwind (released on completion or abort).
    pub anti_stack: Vec<PendingAnti<'a, S>>,
    /// Lazily allocated keyed partner pushdown state for heavy two-source `Call::Select` steps.
    pub pair_probe: Option<Box<PairProbeState<'a, S>>>,
}
