//! Data contracts for keyed antijoin probe targets and pending nested frames.
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use ryo_table::{
    table::schema::ColumnNumber, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// A supported way to evaluate a producer for the requested keys.
#[derive(Clone, Copy)]
pub(crate) enum Form<'a> {
    /// Evaluate a mapped projection over one restricted source.
    Select(SelectedKey<'a>),
    /// Restrict corresponding columns of both inputs.
    Union(&'a [ColumnNumber]),
    /// Restrict the retained left rows of the nested antijoin.
    Anti(&'a AntijoinArguments),
}

/// A key read pushed through the original projection into a single input column.
#[derive(Clone, Copy)]
pub(crate) struct SelectedKey<'a> {
    /// The primary selection, still responsible for its complete predicate and emitted rows.
    pub arguments: &'a SelectArguments,
    /// Which source supplies the requested result column.
    pub term: ProjectedColumn,
}

/// Eligible single-consumer right producer for a keyed antijoin probe.
pub(crate) struct ProbeTarget<'a, S>
where
    S: Tables,
{
    /// Plan node of the eligible right producer.
    pub id: PlanNodeId,
    /// Bound node of the eligible right producer.
    pub node: &'a BoundNode,
    /// Restricted evaluation form supported by that producer.
    pub form: Form<'a>,
    /// Key column on the producer side.
    pub column: ColumnNumber,
    /// Sorted distinct left keys to probe.
    pub keys: S::DistinctKeys,
}

/// Common metadata identifying one restricted probe target.
pub(crate) struct RestrictedTarget<'a, S>
where
    S: Tables,
{
    /// Plan node of the eligible right producer.
    pub id: PlanNodeId,
    /// Bound node of the eligible right producer.
    pub node: &'a BoundNode,
    /// Key column on the producer side.
    pub column: ColumnNumber,
    /// Sorted distinct left keys to probe.
    pub keys: S::DistinctKeys,
}

/// Pending outer antijoin frame while resolving a nested `Form::Anti` producer.
pub(crate) struct PendingAnti<'a, S>
where
    S: Tables,
{
    /// Producer node ID of the nested antijoin.
    pub id: PlanNodeId,
    /// Bound node of the nested antijoin.
    pub node: &'a BoundNode,
    /// Arguments of the nested antijoin.
    pub args: &'a AntijoinArguments,
    /// Gathered restricted left table awaiting release after the right side resolves.
    pub left: S::Table,
}

/// Outcome of gathering the restricted left side of a nested antijoin producer.
pub(crate) enum AntiStep<T> {
    /// Gathering exceeded the input cardinality; fall back to full evaluation.
    Fallback,
    /// The restricted left side has zero rows; the nested antijoin is immediately empty.
    Empty(T),
    /// Pushed the non-empty restricted left frame onto the pending stack.
    Pushed,
}

/// Target metadata for executing a restricted select probe.
pub(crate) struct SelectProbe<'a, S>
where
    S: Tables,
{
    /// Producer node ID of the restricted select.
    pub id: PlanNodeId,
    /// Bound node of the restricted select.
    pub node: &'a BoundNode,
    /// Pushed projection key metadata.
    pub selection_key: SelectedKey<'a>,
    /// Sorted distinct left keys to probe.
    pub keys: S::DistinctKeys,
}

/// Whether `u64::MAX` (`NULL`) key words are discarded when extracting driving join keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NullKeyPolicy {
    /// Exclude `u64::MAX` (SQL/RyoQL equijoin `Select` semantics where null never equals null).
    SkipNull,
    /// Retain `u64::MAX` (`Antijoin` key-equality semantics where null matches null).
    KeepNull,
}

/// Oriented equijoin column pair `(kept, partner)` extracted from a two-source `Select`.
#[derive(Clone, Copy)]
pub(crate) struct PairEquijoinColumns {
    /// Join key column on the driving (`kept`) input.
    pub kept: ColumnNumber,
    /// Join key column on the partner input.
    pub partner: ColumnNumber,
}

/// Whether a derived partner node merits keyed restriction pushdown before extracting keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeEligibility {
    /// Proceed with keyed restriction pushdown.
    Eligible,
    /// Skip keyed restriction and evaluate normally.
    Skip,
}

/// Eligible single-consumer derived node targeted by two-source `Select` keyed pushdown.
pub(crate) struct PairTarget<'a> {
    /// Plan node of the eligible derived producer.
    pub id: PlanNodeId,
    /// Bound node of the eligible derived producer.
    pub node: &'a BoundNode,
    /// Supported restricted form (`Select` or `Anti`).
    pub form: Form<'a>,
}

/// Pending outer frame held across `NeedNode` suspensions during `Select` keyed partner descent.
pub(crate) enum PendingPairFrame<'a, S>
where
    S: Tables,
{
    /// Two-source `Select` whose keyed side was restricted to `filtered_source`.
    Select {
        /// Plan node ID of this derived select.
        id: PlanNodeId,
        /// Bound node of this derived select.
        node: &'a BoundNode,
        /// Authored arguments of this derived select.
        args: &'a SelectArguments,
        /// Companion input ordinal to resolve next.
        other_source: crate::steps::types::SourceOrdinal,
        /// Restricted table for `keyed_source`, owned until unwind completes or aborts.
        filtered_source: S::Table,
    },
    /// `Antijoin` whose left side was restricted to `filtered_left`.
    Anti {
        /// Plan node ID of this derived antijoin.
        id: PlanNodeId,
        /// Bound node of this derived antijoin.
        node: &'a BoundNode,
        /// Authored arguments of this derived antijoin.
        args: &'a AntijoinArguments,
        /// Restricted table for the left side, owned until unwind completes or aborts.
        filtered_left: S::Table,
    },
}

/// Iterative state machine phase for keyed restriction pushdown in `step_select_pair`.
pub(crate) enum PairProbePhase<'a, S>
where
    S: Tables,
{
    /// Descending into `target_id` with sorted distinct `keys` on `target_col`.
    Descend {
        /// Candidate derived producer node to restrict.
        target_id: PlanNodeId,
        /// Output column on `target_id` restricted to `keys`.
        target_col: ColumnNumber,
        /// Store-owned distinct key iterator driving restriction.
        keys: S::DistinctKeys,
        /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
        policy: NullKeyPolicy,
    },
    /// Resuming after executing a closed partition-keyed subgraph whose boundary entry was installed.
    RunSubgraph {
        /// Output node ID of the closed partition-keyed subgraph.
        target_id: PlanNodeId,
        /// All nodes inside the closed subgraph to clear from `frame` and `known` on completion.
        subgraph_nodes: &'a [PlanNodeId],
    },
    /// Unwinding `pair_stack` with an optional restricted child table.
    Unwind {
        /// Restricted result produced by the child, or `None` to fall back to unrestricted pull.
        current: Option<S::Table>,
    },
}
