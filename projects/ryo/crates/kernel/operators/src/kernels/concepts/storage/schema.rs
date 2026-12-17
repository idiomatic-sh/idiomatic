//! Data contracts for checked graph slots and strongly-connected component numbering.
use rustc_hash::FxHashMap;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::{CellWord, RowNumber};

/// A fault resolving input against the supplied table or addressing an inconsistent graph.
#[derive(Debug, Eq, PartialEq)]
pub enum GraphFault {
    /// A named source column was absent from the input shape.
    Table(TableError),
    /// The supplied rows or endpoint kinds are incompatible.
    ShapeMismatch,
}

/// Graph identity. Ordering is the order of raw endpoint words in build 139.
#[derive(Clone, Copy, Debug, Hash, Eq, Ord, PartialOrd, PartialEq)]
pub(crate) struct Vertex(pub CellWord);

/// One directed edge in the ordered component input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DirectedEdge {
    /// Vertex where traversal begins.
    pub(crate) origin: Vertex,
    /// Vertex reached by this edge.
    pub(crate) successor: Vertex,
}

impl From<(CellWord, CellWord)> for DirectedEdge {
    fn from((origin, successor): (CellWord, CellWord)) -> Self {
        Self {
            origin: Vertex(origin),
            successor: Vertex(successor),
        }
    }
}

/// A source vertex together with the row identifying its partition.
#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
pub(crate) struct PartitionedVertex(pub RowNumber, pub Vertex);

/// A mark used by each component traversal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VisitMark {
    /// Node has not been seen in this pass.
    Clear,
    /// Node has been seen in this pass.
    Set,
}

/// Number of a source in this graph's reusable adjacency storage.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct NodeSlot(pub usize);

/// Offset of the next edge to visit in an adjacency list.
#[derive(Debug, Default)]
pub(crate) struct EdgeOffset(pub usize);

/// Paused explicit depth-first visit, with the next outgoing edge to inspect.
#[derive(Debug)]
pub(crate) struct Visit {
    /// Numbered node being visited.
    pub node: NodeSlot,
    /// Offset of its next outgoing edge.
    pub edge: EdgeOffset,
}

/// Both edge directions and the work arrays for iterative strongly connected components.
#[derive(Debug, Default)]
pub(crate) struct Components {
    /// Number assigned on the first occurrence of each word.
    pub slots: FxHashMap<Vertex, NodeSlot>,
    /// Distinct original words in first-occurrence order.
    pub nodes: Vec<Vertex>,
    /// Outgoing numbered endpoints in input order.
    pub forward: Vec<Vec<NodeSlot>>,
    /// Incoming numbered endpoints in input order.
    pub reverse: Vec<Vec<NodeSlot>>,
    /// Reachable words already visited from the current origin.
    pub visited: Vec<VisitMark>,
    /// Nodes with self-loops or membership in nontrivial components.
    pub cyclic: Vec<VisitMark>,
    /// Nodes in forward traversal finishing order.
    pub finish: Vec<NodeSlot>,
    /// Paused DFS frames for the forward traversal.
    pub walk: Vec<Visit>,
    /// Numbered nodes remaining in the current reverse traversal.
    pub pending: Vec<NodeSlot>,
    /// Nodes reached in one strongly connected component.
    pub members: Vec<NodeSlot>,
}
