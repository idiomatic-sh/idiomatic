//! Kernel publication, execution state and reusable file-local graph storage.
use crate::compare::types::AnswerBank;
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::partitions::schema::Partitions;
use crate::kernels::concepts::storage::schema::{Components, NodeSlot, PartitionedVertex, Vertex};
use crate::kernels::types::{Evaluation, KernelOutcome};
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::BoundNode;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::CountAmount;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, ColumnName, RowCount, RowNumber};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Range;

impl<D, S: Tables, P, R> Debug for Evaluation<'_, D, S, P, R> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Evaluation))
            .field(stringify!(node), &self.node)
            .finish_non_exhaustive()
    }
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

/// Source and destination spellings within the same input shape.
#[derive(Clone, Copy, Debug)]
pub struct Endpoints<'a> {
    /// Column holding the starting vertex.
    pub start: &'a ColumnName,
    /// Column holding its successor.
    pub end: &'a ColumnName,
}

/// Output requested by the two public reachability operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destinations {
    /// Every endpoint reachable by one or more edges, in discovery order.
    Reachable,
    /// Only reachable nodes with a self-edge, sorted within each start.
    Fixed,
}

/// Worker-owned graph storage. A rebuild clears all prior memberships and reuses allocated capacity.
#[derive(Debug, Default)]
pub struct GraphScratch {
    /// Edge rows grouped by their source and ordered partition.
    pub(crate) edges: Adjacency,
    /// Physical partition kinds reused when writing a complete graph.
    pub(crate) partition_kinds: Vec<CellKind>,
    /// Reusable membership and DFS stack for one origin.
    pub(crate) walk: Search,
    /// Reachable destination row positions for roots requested from the current index.
    pub(crate) runs: FxHashMap<NodeSlot, Range<RowCount>>,
    /// Consecutive discovery-ordered row positions for the cached runs.
    pub(crate) reached_rows: Vec<RowNumber>,
    /// Scratch arrays for full-table component numbering.
    pub(crate) components: Components,
}

/// Edge membership rebuilt once for a table and direction.
#[derive(Debug, Default)]
pub(crate) struct Adjacency {
    /// Partition column ordinals in written order, retained across invocations.
    pub partition_columns: Vec<ColumnNumber>,
    /// Source row identifying each partition without copying the tuple of cells.
    pub groups: Partitions,
    /// Partition and source for every vertex with at least one outgoing edge.
    pub starts: FxHashMap<PartitionedVertex, NodeSlot>,
    /// Distinct start keys in first-seen insertion order for deterministic traversal.
    pub start_order: Vec<PartitionedVertex>,
    /// Outgoing words in input-row order for each active source slot.
    pub outgoing: Vec<Vec<RowNumber>>,
    /// Partitioned sources with explicit self-edges.
    pub fixed: FxHashSet<PartitionedVertex>,
}

/// Working memory cleared between distinct requested origins.
#[derive(Debug, Default)]
pub(crate) struct Search {
    /// Discovered destinations whose outgoing edges have not yet been visited.
    pub stack: Vec<Vertex>,
    /// Reachable words already visited from the current origin.
    pub visited: FxHashSet<Vertex>,
    /// Vertices inserted in the current walk. This avoids clearing a large retained hash table for small walks.
    pub touched: Vec<Vertex>,
    /// Reachable fixed points sorted before emission for the current source.
    pub found: Vec<Vertex>,
}

/// Borrowed worker scratch passed into `select` and sorted-band evaluation.
pub(crate) struct SelectScratch<'a> {
    /// Deduplication table for single-source distinct projections.
    pub seen: &'a mut DistinctRows,
    /// Lock-free 2-bit answer pages owned by the worker.
    pub answers: &'a mut AnswerBank,
}

/// Result of advancing a two-source `Select` keyed partner pushdown state machine.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) enum PairProbeOutcome<T> {
    /// Suspended awaiting upstream node execution.
    NeedNode(PlanNodeId),
    /// Completed with a restricted owned partner table.
    Restricted(T),
    /// Partner could not be restricted; fall back to standard pull.
    Fallback,
}

/// Outcome of resolving a two-source `Select` partner reader.
pub(super) enum PairPartner<'r, Store>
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
pub(super) struct PairDescent<'r, S>
where
    S: Tables,
{
    /// Target derived node ID.
    pub(super) target_id: PlanNodeId,
    /// Bound target node metadata.
    pub(super) target_node: &'r BoundNode,
    /// Output column on `target_node` restricted to `keys`.
    pub(super) target_col: ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    pub(super) keys: S::DistinctKeys,
    /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
    pub(super) policy: NullKeyPolicy,
}

/// Descent inputs for `descend_partition_subgraph`.
pub(super) struct SubgraphDescent<S>
where
    S: Tables,
{
    /// Output node ID of the closed partition-keyed subgraph.
    pub(super) target_id: PlanNodeId,
    /// Output column on `target_id` restricted to `keys`.
    pub(super) target_col: ColumnNumber,
    /// Store-owned distinct key iterator driving restriction.
    pub(super) keys: S::DistinctKeys,
    /// Whether `u64::MAX` (`NULL`) keys must be skipped during gather.
    pub(super) policy: NullKeyPolicy,
}

/// Metadata identifying one unwinding restricted two-source select frame.
#[derive(Clone, Copy)]
pub(super) struct RestrictedSelectFrame<'r> {
    /// Plan node ID of this derived select.
    pub(super) id: PlanNodeId,
    /// Bound node of this derived select.
    pub(super) node: &'r BoundNode,
    /// Authored arguments of this derived select.
    pub(super) args: &'r SelectArguments,
    /// Companion input ordinal to resolve next.
    pub(super) other_source: SourceOrdinal,
}
