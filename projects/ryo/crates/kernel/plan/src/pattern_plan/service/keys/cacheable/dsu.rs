//! Path-compressing DSU data structure for linear-time `KeyedNested` unavailability closure.

use std::collections::VecDeque;

/// Byte marker for an untainted keyable edge during BFS unavailability closure.
const EDGE_UNTAINTED: u8 = 0;

/// Byte marker for a tainted keyable edge during BFS unavailability closure.
const EDGE_TAINTED: u8 = 1;

/// Closed result of popping the next tainted keyable edge from `TaintDsu`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NextTaintedEdge {
    /// Taint queue is empty.
    Empty,
    /// Next tainted keyable edge identifier.
    Edge(usize),
}

/// Whether a keyable edge node has not yet been tainted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeTaintState {
    /// Keyable edge is still untainted.
    Untainted,
    /// Keyable edge has already been tainted.
    Tainted,
}

/// Path-compressing DSU + taint queue jumping over already-tainted keyable edges in O(alpha(M)).
pub(super) struct TaintDsu {
    /// DSU parent pointer pointing toward the nearest untainted ancestor keyable edge.
    parent: Vec<usize>,
    /// Per-edge taint byte flag (`EDGE_UNTAINTED` or `EDGE_TAINTED`).
    tainted: Vec<u8>,
    /// FIFO queue of newly tainted keyable edges awaiting descendant/slot propagation.
    edge_queue: VecDeque<usize>,
}

impl TaintDsu {
    /// Allocate a fresh untainted DSU sized for `edge_count` keyable edge nodes.
    pub(super) fn new(edge_count: usize) -> Self {
        Self {
            parent: (0..edge_count).collect(),
            tainted: vec![EDGE_UNTAINTED; edge_count],
            edge_queue: VecDeque::with_capacity(edge_count.min(16_usize)),
        }
    }

    /// Return whether `edge_node` is still untainted.
    pub(super) fn state_of(&self, edge_node: usize) -> EdgeTaintState {
        if self.tainted.get(edge_node).copied() == Some(EDGE_UNTAINTED) {
            EdgeTaintState::Untainted
        } else {
            EdgeTaintState::Tainted
        }
    }

    /// Iterative path-compressing DSU representative returning the nearest untainted ancestor keyable edge.
    pub(super) fn root_of(&mut self, mut node: usize) -> usize {
        let mut root = node;
        while let Some(&next) = self.parent.get(root)
            && next != root
        {
            root = next;
        }
        while let Some(&next) = self.parent.get(node)
            && next != root
        {
            if let Some(slot) = self.parent.get_mut(node) {
                *slot = root;
            }
            node = next;
        }
        root
    }

    /// Mark `edge_node` tainted, link it to `parent_edge`'s untainted representative, and enqueue it.
    pub(super) fn taint_edge(&mut self, edge_node: usize, parent_edge: usize) {
        let Some(mark) = self.tainted.get_mut(edge_node) else {
            return;
        };
        if *mark == EDGE_TAINTED {
            return;
        }
        *mark = EDGE_TAINTED;
        let root = self.root_of(parent_edge);
        if let Some(slot) = self.parent.get_mut(edge_node) {
            *slot = root;
        }
        self.edge_queue.push_back(edge_node);
    }

    /// Pop the next tainted keyable edge waiting for slot and child propagation.
    pub(super) fn pop_tainted(&mut self) -> NextTaintedEdge {
        match self.edge_queue.pop_front() {
            Some(edge_node) => NextTaintedEdge::Edge(edge_node),
            None => NextTaintedEdge::Empty,
        }
    }
}
