//! Single-pass O(M) builder for `CacheScanGraph` with flat CSR and intrusive-slab adjacency storage.

use super::super::super::super::types::{
    Comparison, EdgeKey, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use super::taint::TaintClosure;
use super::{
    CacheScanGraph, KeyableEdgeNode, REF_NONE, SealBinding, SeenRef, ShapeSlot, SliceSpan,
    seal_binding, shape_capture_slot,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_table::table::types::Count;

/// Traversal scope while scanning a `KeyedNested` descendant target for outer-slot dependencies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum QuantifierScope {
    /// Strictly outside bounded quantifiers (`Exists` only); exports slots and skips non-binding probes.
    Unbounded,
    /// Inside a binding `First` or `Last` bounded quantifier; exports bounded slots, forbids outer deps.
    BoundedPosition,
    /// Inside a binding `Count` or `MoreThan` cardinality quantifier; exports bounded and cardinality slots.
    BoundedCardinality,
    /// Inside a non-binding probe (`Absent` or `Count(0)`) nested under a bounded quantifier;
    /// exports no slots, but still forbids outer-slot dependencies anywhere in its subtree.
    BoundedNonBinding,
}

/// Current open slot run while building `slot_bind_ranges` CSR in a single linear pass.
#[derive(Clone, Copy)]
enum ActiveBindRun {
    /// No entries processed yet.
    Empty,
    /// Active run for `slot` starting at `start`.
    Run {
        /// Inner capture slot being grouped.
        slot: Count,
        /// Start offset inside `slot_bind_data`.
        start: usize,
    },
}

/// Whether an edge's navigation axis supports `EdgeKey::Equal` inference (and thus `CollectKeys` skipping).
const fn edge_is_keyable(edge: &StructuralEdge) -> SeenRef {
    if matches!(edge.seal, Seal::Exists)
        && matches!(
            edge.navigation,
            Navigation::Descendant
                | Navigation::Field(_)
                | Navigation::Child
                | Navigation::After
                | Navigation::Before
        )
    {
        SeenRef::Yes
    } else {
        SeenRef::No
    }
}

/// Advance the quantifier scope across `edge.seal`.
const fn child_quantifier_scope(scope: QuantifierScope, seal: Seal) -> QuantifierScope {
    match (scope, seal) {
        (QuantifierScope::BoundedNonBinding, _) => QuantifierScope::BoundedNonBinding,
        (QuantifierScope::BoundedCardinality, _) | (_, Seal::Count(_) | Seal::MoreThan(_)) => {
            QuantifierScope::BoundedCardinality
        }
        (QuantifierScope::BoundedPosition, _) | (_, Seal::First | Seal::Last) => {
            QuantifierScope::BoundedPosition
        }
        (QuantifierScope::Unbounded, Seal::Exists | Seal::Absent) => QuantifierScope::Unbounded,
    }
}

/// Explicit DFS work item for one-pass O(M) `CacheScanGraph` construction.
enum ScanAction<'a> {
    /// Visit `shape` under `scope` and nearest enclosing keyable edge `edge_node`.
    EnterShape {
        /// Shape node being visited.
        shape: &'a StructuralMatch,
        /// Active quantifier scope.
        scope: QuantifierScope,
        /// Nearest enclosing `Unbounded` keyable edge (`0` if none).
        edge_node: usize,
    },
    /// Enter one `Unbounded` keyable edge, allocating its preorder node ID and pushing `LeaveEdge`.
    EnterKeyableEdge {
        /// Enclosing keyable edge node ID (`0` if top-level).
        parent_edge: usize,
        /// Keyable edge being entered.
        edge: &'a StructuralEdge,
    },
    /// Close `edge_node`'s Euler-tour interval after all nested keyable edges have been assigned.
    LeaveKeyableEdge {
        /// Keyable edge node ID being closed.
        edge_node: usize,
    },
}

/// Cohesive builder accumulating the flat `CacheScanGraph` in one DFS pass.
struct GraphBuilder<'a> {
    /// Partially built graph.
    graph: CacheScanGraph,
    /// Raw `(slot, edge_node)` pairs collected in ascending preorder `edge_node` order.
    raw_slot_binds: Vec<(Count, usize)>,
    /// Explicit DFS stack.
    stack: Vec<ScanAction<'a>>,
}

impl<'a> GraphBuilder<'a> {
    /// Record direct inline join references on `shape` and enqueue outgoing edges onto `self.stack`.
    fn process_shape(
        &mut self,
        shape: &'a StructuralMatch,
        scope: QuantifierScope,
        edge_node: usize,
    ) {
        if scope != QuantifierScope::BoundedNonBinding
            && let ShapeSlot::Slot(slot) = shape_capture_slot(shape)
        {
            self.graph.inner_slots.extend([slot]);
            if scope != QuantifierScope::Unbounded {
                self.graph.bounded_slots.extend([slot]);
            }
            if scope == QuantifierScope::BoundedCardinality {
                self.graph.cardinality_slots.extend([slot]);
            }
            if edge_node > 0 {
                if let Some(node) = self.graph.edges.get_mut(edge_node) {
                    node.direct_bound_slots.push(slot);
                }
                self.raw_slot_binds.push((slot, edge_node));
            }
        }
        for test in &shape.tests {
            let StructuralTest::Join {
                other_slot,
                comparison,
                ..
            } = test
            else {
                continue;
            };
            if scope != QuantifierScope::Unbounded {
                self.graph.bounded_refs.push(*other_slot);
            }
            if edge_node > 0
                && scope != QuantifierScope::BoundedNonBinding
                && *comparison == Comparison::Equal
            {
                self.graph.push_producer_ref(*other_slot, edge_node);
            }
        }
        for edge in shape.edges.iter().rev() {
            if seal_binding(edge.seal) == SealBinding::NonBinding {
                if scope == QuantifierScope::Unbounded {
                    continue;
                }
                if let EdgeKey::Equal { owner, .. } = edge.key {
                    self.graph.bounded_refs.push(owner);
                }
                self.stack.push(ScanAction::EnterShape {
                    shape: &edge.target,
                    scope: QuantifierScope::BoundedNonBinding,
                    edge_node,
                });
                continue;
            }
            if scope == QuantifierScope::Unbounded && edge_is_keyable(edge) == SeenRef::Yes {
                self.stack.push(ScanAction::EnterKeyableEdge {
                    parent_edge: edge_node,
                    edge,
                });
                continue;
            }
            let next_scope = child_quantifier_scope(scope, edge.seal);
            if let EdgeKey::Equal { owner, .. } = edge.key {
                if next_scope != QuantifierScope::Unbounded {
                    self.graph.bounded_refs.push(owner);
                }
                if edge_node > 0 {
                    self.graph.push_producer_ref(owner, edge_node);
                }
            }
            self.stack.push(ScanAction::EnterShape {
                shape: &edge.target,
                scope: next_scope,
                edge_node,
            });
        }
    }

    /// Freeze `self.raw_slot_binds` into a flat sorted CSR index on `self.graph` in a single pass.
    fn finish(mut self) -> CacheScanGraph {
        let edge_count = self.graph.edges.len();
        if let Some(root_node) = self.graph.edges.first_mut() {
            root_node.tout = edge_count;
        }
        self.raw_slot_binds
            .sort_unstable_by_key(|&(slot, edge_node)| (usize::from(slot), edge_node));
        self.graph.slot_bind_data.reserve(self.raw_slot_binds.len());
        let mut active = ActiveBindRun::Empty;
        for (slot, edge_node) in self.raw_slot_binds {
            let pos = self.graph.slot_bind_data.len();
            self.graph.slot_bind_data.push(edge_node);
            match active {
                ActiveBindRun::Empty => {
                    active = ActiveBindRun::Run { slot, start: pos };
                }
                ActiveBindRun::Run {
                    slot: prev_slot,
                    start,
                } if prev_slot != slot => {
                    self.graph.slot_bind_ranges.extend([(
                        prev_slot,
                        SliceSpan {
                            start,
                            len: pos.saturating_sub(start),
                        },
                    )]);
                    active = ActiveBindRun::Run { slot, start: pos };
                }
                ActiveBindRun::Run { .. } => {}
            }
        }
        if let ActiveBindRun::Run { slot, start } = active {
            let len = self.graph.slot_bind_data.len().saturating_sub(start);
            self.graph
                .slot_bind_ranges
                .extend([(slot, SliceSpan { start, len })]);
        }
        self.graph
    }
}

/// Build the single-pass O(M) `CacheScanGraph` of `target`, returning `(graph, visits)`.
pub(super) fn build_cache_scan_graph(target: &StructuralMatch) -> (CacheScanGraph, usize) {
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(ScanAction::EnterShape {
        shape: target,
        scope: QuantifierScope::Unbounded,
        edge_node: 0,
    });
    let mut edges = Vec::with_capacity(8_usize);
    edges.push(KeyableEdgeNode::empty(0, 1));
    let mut builder = GraphBuilder {
        graph: CacheScanGraph {
            inner_slots: FxHashSet::with_hasher(FxBuildHasher),
            bounded_slots: FxHashSet::with_hasher(FxBuildHasher),
            cardinality_slots: FxHashSet::with_hasher(FxBuildHasher),
            bounded_refs: Vec::new(),
            edges,
            slot_bind_ranges: FxHashMap::with_hasher(FxBuildHasher),
            slot_bind_data: Vec::new(),
            producer_ref_heads: FxHashMap::with_hasher(FxBuildHasher),
            producer_ref_nodes: Vec::new(),
            producer_order: Vec::new(),
        },
        raw_slot_binds: Vec::with_capacity(4_usize),
        stack,
    };
    let mut visits = 0_usize;
    while let Some(action) = builder.stack.pop() {
        match action {
            ScanAction::EnterShape {
                shape,
                scope,
                edge_node,
            } => {
                visits = visits.saturating_add(1);
                builder.process_shape(shape, scope, edge_node);
            }
            ScanAction::EnterKeyableEdge { parent_edge, edge } => {
                let child_id = builder.graph.edges.len();
                builder
                    .graph
                    .edges
                    .push(KeyableEdgeNode::empty(parent_edge, child_id + 1));
                if let Some(parent_node) = builder.graph.edges.get_mut(parent_edge) {
                    parent_node.children.push(child_id);
                }
                if let EdgeKey::Equal { owner, .. } = edge.key {
                    builder.graph.push_producer_ref(owner, child_id);
                }
                builder.stack.push(ScanAction::LeaveKeyableEdge {
                    edge_node: child_id,
                });
                builder.stack.push(ScanAction::EnterShape {
                    shape: &edge.target,
                    scope: child_quantifier_scope(QuantifierScope::Unbounded, edge.seal),
                    edge_node: child_id,
                });
            }
            ScanAction::LeaveKeyableEdge { edge_node } => {
                let tout = builder.graph.edges.len();
                if let Some(node) = builder.graph.edges.get_mut(edge_node) {
                    node.tout = tout;
                }
            }
        }
    }
    (builder.finish(), visits)
}

/// Process all equality references to unavailable `slot` using `closure`.
pub(super) fn propagate_producer_refs(
    graph: &CacheScanGraph,
    closure: &mut TaintClosure,
    slot: Count,
) {
    let Some(&head) = graph.producer_ref_heads.get(&slot) else {
        return;
    };
    let mut ref_idx = head;
    while ref_idx != REF_NONE {
        let Some(&node) = graph.producer_ref_nodes.get(ref_idx) else {
            break;
        };
        ref_idx = node.next;
        closure.climb_and_taint(graph, slot, node.edge_node);
    }
}

/// Record pairwise equality dependencies between `slots` of one equality `MatchCondition` into `graph`.
pub(super) fn link_condition_equality_slots(graph: &mut CacheScanGraph, slots: &[Count]) {
    for &consumer in slots {
        let Some(&span) = graph.slot_bind_ranges.get(&consumer) else {
            continue;
        };
        if span.len == 0_usize {
            continue;
        }
        graph.link_consumer_span(consumer, span, slots);
    }
}
