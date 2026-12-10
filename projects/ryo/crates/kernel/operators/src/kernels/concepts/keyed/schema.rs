//! Data contracts for keyed antijoin probe targets and pending nested frames.
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::select::types::{
    ProjectedColumn, SelectArguments,
};
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::BoundNode;
use ryo_table::{ColumnNumber, Tables};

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
