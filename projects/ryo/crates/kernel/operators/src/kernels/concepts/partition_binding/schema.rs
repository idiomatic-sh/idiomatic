//! Data contracts for closed partition-keyed subgraph pushdown.
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;

/// Whether the physical frame slots mapped to a subgraph are all currently vacant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAvailability {
    /// Every node in the closed subgraph maps to a vacant physical frame slot.
    Vacant,
    /// At least one node in the closed subgraph collides with an occupied slot.
    Occupied,
}

/// Single partitioned boundary `Select` entry of a closed partition-keyed subgraph.
#[derive(Clone, Copy, Debug)]
pub struct PartitionEntry<'a> {
    /// Plan node ID of the boundary `Select` entry inside the closed subgraph.
    pub entry_id: PlanNodeId,
    /// Bound node of `entry_id`.
    pub entry_node: &'a BoundNode,
    /// Authored arguments of `entry_id`.
    pub entry_args: &'a SelectArguments,
    /// Input ordinal of `entry_id` reading the partitioned boundary source.
    pub keyed_source: SourceOrdinal,
    /// Column on `keyed_source` restricted by the driving keys.
    pub keyed_col: ColumnNumber,
    /// External `Producer::Node` inputs read by the closed subgraph that must be ready first.
    pub external_nodes: &'a [PlanNodeId],
    /// All plan node IDs inside the closed subgraph (cleaned from `frame` and `known` on exit).
    pub subgraph_nodes: &'a [PlanNodeId],
}

/// Result of checking whether a derived partner can be restricted in the current frame.
#[derive(Debug, Clone, Copy)]
pub enum PartitionLookup<'a> {
    /// Fall back to ordinary producer execution.
    Unavailable,
    /// The boundary and its prerequisites are suitable for key restriction.
    Ready(PartitionEntry<'a>),
}
