//! FIFO BFS unavailability closure driving `TaintDsu` for `KeyedNested` cacheability analysis.

use super::dsu::{EdgeTaintState, NextTaintedEdge, TaintDsu};
use super::{CacheScanGraph, KeyableEdgeNode, SeenRef};
use rustc_hash::FxHashSet;
use ryo_table::table::types::Count;
use std::collections::VecDeque;

/// Closed result of popping the next unavailable slot from `TaintClosure`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NextSlot {
    /// Slot queue is empty.
    Empty,
    /// Next unavailable producer slot to propagate.
    Slot(Count),
}

/// Cohesive BFS unavailability closure wrapping `TaintDsu` and the unavailable-slot queue.
pub(super) struct TaintClosure {
    /// Accumulated unavailable (outer or transitively skipped-producer) slots.
    unavail_set: FxHashSet<Count>,
    /// FIFO queue of newly unavailable producer slots awaiting propagation.
    slot_queue: VecDeque<Count>,
    /// Path-compressing DSU + tainted edge queue.
    dsu: TaintDsu,
}

impl TaintClosure {
    /// Initialize unavailability closure seeded with `owner_set` and outer producers of `graph`.
    pub(super) fn new(owner_set: &FxHashSet<Count>, graph: &CacheScanGraph) -> Self {
        let mut unavail_set: FxHashSet<Count> = owner_set.iter().copied().collect();
        let mut slot_queue: VecDeque<Count> = owner_set.iter().copied().collect();
        for &producer in &graph.producer_order {
            if !graph.inner_slots.contains(&producer) && unavail_set.insert(producer) {
                slot_queue.push_back(producer);
            }
        }
        Self {
            unavail_set,
            slot_queue,
            dsu: TaintDsu::new(graph.edges.len()),
        }
    }

    /// Pop the next unavailable slot from the BFS queue.
    pub(super) fn pop_slot(&mut self) -> NextSlot {
        match self.slot_queue.pop_front() {
            Some(slot) => NextSlot::Slot(slot),
            None => NextSlot::Empty,
        }
    }

    /// Consume `self` and return the final set of unavailable slots.
    pub(super) fn into_unavail_set(self) -> FxHashSet<Count> {
        self.unavail_set
    }

    /// Climb untainted keyable ancestors starting at `start_edge` until reaching a binder of `slot`.
    pub(super) fn climb_and_taint(
        &mut self,
        graph: &CacheScanGraph,
        slot: Count,
        start_edge: usize,
    ) {
        let mut cur = self.dsu.root_of(start_edge);
        while cur != 0 {
            if graph.edge_binds_slot(cur, slot) == SeenRef::Yes {
                break;
            }
            let par = graph.edges.get(cur).map_or(0, |edge| edge.parent);
            self.dsu.taint_edge(cur, par);
            cur = self.dsu.root_of(cur);
        }
    }

    /// Enqueue directly bound slots and untainted children of one tainted keyable edge `node`.
    fn propagate_tainted_node(&mut self, graph: &CacheScanGraph, node: &KeyableEdgeNode) {
        for &bound_slot in &node.direct_bound_slots {
            if self.unavail_set.insert(bound_slot) {
                self.slot_queue.push_back(bound_slot);
            }
        }
        for &child in &node.children {
            if self.dsu.state_of(child) == EdgeTaintState::Untainted {
                let par = graph.edges.get(child).map_or(0, |edge| edge.parent);
                self.dsu.taint_edge(child, par);
            }
        }
    }

    /// Drain all currently queued tainted keyable edges, marking their bound slots unavailable.
    pub(super) fn drain_tainted_edges(&mut self, graph: &CacheScanGraph) {
        while let NextTaintedEdge::Edge(edge_node) = self.dsu.pop_tainted() {
            let Some(node) = graph.edges.get(edge_node) else {
                continue;
            };
            self.propagate_tainted_node(graph, node);
        }
    }
}
