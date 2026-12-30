//! Single-pass O(M) `CacheScanGraph` builder, DSU taint closure, and linear-time cacheability analysis.

use super::keys_summary;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    ActiveBindRun, BuiltCacheScanGraph, CacheScanGraph, CondSlotScratch, EdgeNodeId,
    GraphBuildState, KeyableEdgeLink, KeyableEdgeNode, QuantifierScope, ScanAction, SealBinding,
    SeenRef, ShapeSlot, SlabLink, SliceSpan, SlotEdgeBind, TaintDsu, TaintFlag, TaintWork,
    TargetCacheSummary, TargetCacheability,
};
use crate::pattern_plan::types::{
    Comparison, EdgeKey, MatchCondition, MatchValue, Navigation, Seal, Series, StructuralMatch,
    StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::table::types::Count;
use std::collections::VecDeque;

/// Advance the quantifier scope across `seal`.
fn next_quantifier_scope(scope: QuantifierScope, seal: Seal) -> QuantifierScope {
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

/// Process one shape's slots, inline joins, and child edges into `GraphBuildState`.
pub(super) fn process_graph_shape<'a>(
    state: &mut GraphBuildState<'a>,
    shape: &'a StructuralMatch,
    scope: QuantifierScope,
    edge_link: KeyableEdgeLink,
) {
    if scope != QuantifierScope::BoundedNonBinding
        && let ShapeSlot::Slot(slot) = keys_summary::shape_slot(shape)
    {
        state.graph.inner_slots.extend([slot]);
        if scope != QuantifierScope::Unbounded {
            state.graph.bounded_slots.extend([slot]);
        }
        if scope == QuantifierScope::BoundedCardinality {
            state.graph.cardinality_slots.extend([slot]);
        }
        if let KeyableEdgeLink::Edge(edge_node) = edge_link {
            if let Some(node) = state.graph.edges.get_mut(edge_node.0) {
                node.direct_bound_slots.push(slot);
            }
            state.raw_slot_binds.push(SlotEdgeBind { slot, edge_node });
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
            state.graph.bounded_refs.push(*other_slot);
        }
        if let KeyableEdgeLink::Edge(edge_node) = edge_link
            && scope != QuantifierScope::BoundedNonBinding
            && *comparison == Comparison::Equal
        {
            keys_summary::push_producer_ref(&mut state.graph, *other_slot, edge_node);
        }
    }
    let parent_edge_id = match edge_link {
        KeyableEdgeLink::Root => EdgeNodeId(0),
        KeyableEdgeLink::Edge(id) => id,
    };
    for edge in shape.edges.iter().rev() {
        if keys_summary::seal_binding(edge.seal) == SealBinding::NonBinding {
            if scope == QuantifierScope::Unbounded {
                continue;
            }
            if let EdgeKey::Equal { owner, .. } = edge.key {
                state.graph.bounded_refs.push(owner);
            }
            state.stack.push(ScanAction::EnterShape {
                shape: &edge.target,
                scope: QuantifierScope::BoundedNonBinding,
                edge_node: edge_link,
            });
            continue;
        }
        let keyable = matches!(edge.seal, Seal::Exists)
            && matches!(
                edge.navigation,
                Navigation::Descendant
                    | Navigation::Field(_)
                    | Navigation::Child
                    | Navigation::After
                    | Navigation::Before
            );
        if scope == QuantifierScope::Unbounded && keyable {
            state.stack.push(ScanAction::EnterKeyableEdge {
                parent_edge: parent_edge_id,
                edge,
            });
            continue;
        }
        let next_scope = next_quantifier_scope(scope, edge.seal);
        if let EdgeKey::Equal { owner, .. } = edge.key {
            if next_scope != QuantifierScope::Unbounded {
                state.graph.bounded_refs.push(owner);
            }
            if let KeyableEdgeLink::Edge(edge_node) = edge_link {
                keys_summary::push_producer_ref(&mut state.graph, owner, edge_node);
            }
        }
        state.stack.push(ScanAction::EnterShape {
            shape: &edge.target,
            scope: next_scope,
            edge_node: edge_link,
        });
    }
}

/// Group sorted `raw_slot_binds` by slot into flat CSR `SliceSpan` ranges.
fn build_edge_bind_ranges(raw_slot_binds: &[SlotEdgeBind]) -> FxHashMap<Count, SliceSpan> {
    let mut ranges: FxHashMap<Count, SliceSpan> = FxHashMap::with_hasher(FxBuildHasher);
    let mut active = ActiveBindRun::Empty;
    for (pos, entry) in raw_slot_binds.iter().enumerate() {
        let slot = entry.slot;
        match active {
            ActiveBindRun::Empty => {
                active = ActiveBindRun::Run {
                    slot,
                    start: Count(pos),
                };
            }
            ActiveBindRun::Run {
                slot: prev_slot,
                start,
            } if prev_slot != slot => {
                ranges.extend([(
                    prev_slot,
                    SliceSpan {
                        start,
                        len: Count(pos.saturating_sub(start.0)),
                    },
                )]);
                active = ActiveBindRun::Run {
                    slot,
                    start: Count(pos),
                };
            }
            ActiveBindRun::Run { .. } => {}
        }
    }
    if let ActiveBindRun::Run { slot, start } = active {
        let len = Count(raw_slot_binds.len().saturating_sub(start.0));
        ranges.extend([(slot, SliceSpan { start, len })]);
    }
    ranges
}

/// Build the single-pass O(M) `CacheScanGraph` paired with shape visit count.
fn build_cache_scan_graph(target: &StructuralMatch) -> BuiltCacheScanGraph {
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(ScanAction::EnterShape {
        shape: target,
        scope: QuantifierScope::Unbounded,
        edge_node: KeyableEdgeLink::Root,
    });
    let mut edges = Vec::with_capacity(8_usize);
    edges.push(KeyableEdgeNode {
        parent: EdgeNodeId(0),
        tout: EdgeNodeId(1),
        children: Vec::new(),
        direct_bound_slots: Vec::new(),
    });
    let mut state = GraphBuildState {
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
    let mut visits = Count::ZERO;
    while let Some(action) = state.stack.pop() {
        match action {
            ScanAction::EnterShape {
                shape,
                scope,
                edge_node,
            } => {
                visits.0 = visits.0.saturating_add(1);
                process_graph_shape(&mut state, shape, scope, edge_node);
            }
            ScanAction::EnterKeyableEdge { parent_edge, edge } => {
                let child_id = EdgeNodeId(state.graph.edges.len());
                let new_node =
                    keys_summary::empty_keyable_edge_node(parent_edge, EdgeNodeId(child_id.0 + 1));
                state.graph.edges.push(new_node);
                if let Some(parent_node) = state.graph.edges.get_mut(parent_edge.0) {
                    parent_node.children.push(child_id);
                }
                if let EdgeKey::Equal { owner, .. } = edge.key {
                    keys_summary::push_producer_ref(&mut state.graph, owner, child_id);
                }
                state.stack.push(ScanAction::LeaveKeyableEdge {
                    edge_node: child_id,
                });
                let next_scope = next_quantifier_scope(QuantifierScope::Unbounded, edge.seal);
                state.stack.push(ScanAction::EnterShape {
                    shape: &edge.target,
                    scope: next_scope,
                    edge_node: KeyableEdgeLink::Edge(child_id),
                });
            }
            ScanAction::LeaveKeyableEdge { edge_node } => {
                let tout = EdgeNodeId(state.graph.edges.len());
                if let Some(node) = state.graph.edges.get_mut(edge_node.0) {
                    node.tout = tout;
                }
            }
        }
    }
    let edge_count = EdgeNodeId(state.graph.edges.len());
    if let Some(root_node) = state.graph.edges.first_mut() {
        root_node.tout = edge_count;
    }
    state
        .raw_slot_binds
        .sort_unstable_by_key(|entry| (usize::from(entry.slot), entry.edge_node.0));
    state.graph.slot_bind_ranges = build_edge_bind_ranges(state.raw_slot_binds.as_slice());
    state.graph.slot_bind_data = state
        .raw_slot_binds
        .into_iter()
        .map(|entry| entry.edge_node)
        .collect();
    BuiltCacheScanGraph {
        graph: state.graph,
        visits,
    }
}

/// Populate `scratch.slots` with all capture slots referenced by `cond`.
pub(super) fn fill_cond_slots<'a>(scratch: &mut CondSlotScratch<'a>, cond: &'a MatchCondition) {
    scratch.vals.clear();
    scratch.vals.shrink_to(64_usize);
    scratch.slots.clear();
    scratch.slots.shrink_to(64_usize);
    scratch.vals.push(&cond.left);
    scratch.vals.push(&cond.right);
    while let Some(val) = scratch.vals.pop() {
        match val {
            MatchValue::Read(slot, _)
            | MatchValue::LeadingGap(slot)
            | MatchValue::TrailingGap(slot)
            | MatchValue::AncestorCount(slot, _)
            | MatchValue::ChildCount(slot, _) => scratch.slots.push(*slot),
            MatchValue::Between(lhs, rhs) => {
                scratch.slots.push(*lhs);
                scratch.slots.push(*rhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => scratch.vals.push(inner),
            MatchValue::Tuple(items) => scratch.vals.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                scratch.vals.push(lhs);
                scratch.vals.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
}

/// Link all edge nodes in `start..end` as equality references of `producer`.
pub(super) fn link_producer_span(
    graph: &mut CacheScanGraph,
    producer: Count,
    start: Count,
    end: Count,
) {
    let mut pos = start.0;
    while pos < end.0 {
        if let Some(&edge_node) = graph.slot_bind_data.get(pos) {
            keys_summary::push_producer_ref(graph, producer, edge_node);
        }
        pos += 1_usize;
    }
}

/// Record pairwise equality dependencies for one condition's referenced slots into `graph`.
pub(super) fn link_cond_equality_slots(graph: &mut CacheScanGraph, slots: &[Count]) {
    for &consumer in slots {
        let Some(&span) = graph.slot_bind_ranges.get(&consumer) else {
            continue;
        };
        if span.len.0 == 0_usize {
            continue;
        }
        let end = Count(span.start.0.saturating_add(span.len.0));
        slots.iter().copied().for_each(|producer| {
            if producer != consumer {
                link_producer_span(graph, producer, span.start, end);
            }
        });
    }
}

/// Compute unavailable (outer or transitively skipped-producer) slots in O((M + R) alpha(M)).
fn compute_unavailable_slots(
    graph: &CacheScanGraph,
    owner_set: &FxHashSet<Count>,
) -> FxHashSet<Count> {
    let mut unavail_set: FxHashSet<Count> = owner_set.iter().copied().collect();
    let mut work: VecDeque<TaintWork> = owner_set.iter().copied().map(TaintWork::Slot).collect();
    for &producer in &graph.producer_order {
        if !graph.inner_slots.contains(&producer) && unavail_set.insert(producer) {
            work.push_back(TaintWork::Slot(producer));
        }
    }
    let edge_count = graph.edges.len();
    let mut dsu = TaintDsu {
        parent: (0..edge_count).map(EdgeNodeId).collect(),
        tainted: vec![TaintFlag::Untainted; edge_count],
        edge_queue: VecDeque::with_capacity(edge_count.min(16_usize)),
    };
    loop {
        if let Some(edge_node) = dsu.edge_queue.pop_front() {
            if let Some(node) = graph.edges.get(edge_node.0) {
                node.direct_bound_slots
                    .iter()
                    .copied()
                    .for_each(|bound_slot| {
                        if unavail_set.insert(bound_slot) {
                            work.push_back(TaintWork::Slot(bound_slot));
                        }
                    });
                node.children.iter().copied().for_each(|child| {
                    if dsu.tainted.get(child.0).copied() == Some(TaintFlag::Untainted) {
                        let par = match graph.edges.get(child.0) {
                            Some(edge) => edge.parent,
                            None => EdgeNodeId(0),
                        };
                        keys_summary::taint_edge(&mut dsu, child, par);
                    }
                });
            }
            continue;
        }
        let Some(item) = work.pop_front() else {
            break;
        };
        match item {
            TaintWork::Slot(slot) => {
                if let Some(&SlabLink::Node(head)) = graph.producer_ref_heads.get(&slot) {
                    work.push_front(TaintWork::RefNode {
                        slot,
                        ref_idx: head,
                    });
                }
            }
            TaintWork::RefNode { slot, ref_idx } => {
                let Some(&node) = graph.producer_ref_nodes.get(ref_idx.0) else {
                    continue;
                };
                if let SlabLink::Node(next_idx) = node.next {
                    work.push_front(TaintWork::RefNode {
                        slot,
                        ref_idx: next_idx,
                    });
                }
                let cur = keys_summary::dsu_root(&mut dsu.parent, node.edge_node);
                if cur.0 != 0 {
                    work.push_front(TaintWork::Climb {
                        slot,
                        edge_node: cur,
                    });
                }
            }
            TaintWork::Climb { slot, edge_node } => {
                let cur = keys_summary::dsu_root(&mut dsu.parent, edge_node);
                if cur.0 == 0 || keys_summary::edge_binds_slot(graph, cur, slot) == SeenRef::Yes {
                    continue;
                }
                let par = match graph.edges.get(cur.0) {
                    Some(edge) => edge.parent,
                    None => EdgeNodeId(0),
                };
                keys_summary::taint_edge(&mut dsu, cur, par);
                let next = keys_summary::dsu_root(&mut dsu.parent, cur);
                if next.0 != 0 {
                    work.push_front(TaintWork::Climb {
                        slot,
                        edge_node: next,
                    });
                }
            }
        }
    }
    unavail_set
}

/// Perform linear-time `KeyedNested` descendant cacheability analysis.
pub(super) fn analyze_nested_desc_cacheability(
    target: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
    conditions: &[MatchCondition],
) -> TargetCacheSummary {
    let BuiltCacheScanGraph { mut graph, visits } = build_cache_scan_graph(target);
    if graph.bounded_slots.is_empty() && graph.bounded_refs.is_empty() {
        return TargetCacheSummary {
            bounded_ok: TargetCacheability::Cacheable,
            cardinality_slots: graph.cardinality_slots,
            visits,
        };
    }
    let mut scratch = CondSlotScratch {
        vals: Vec::with_capacity(8_usize),
        slots: Vec::with_capacity(8_usize),
    };
    for cond in conditions {
        if cond.comparison == Comparison::Equal {
            fill_cond_slots(&mut scratch, cond);
            link_cond_equality_slots(&mut graph, scratch.slots.as_slice());
        }
    }
    let unavail_set = compute_unavailable_slots(&graph, owner_set);
    for slot in &graph.bounded_refs {
        if matches!(graph.inner_slots.get(slot), None) || matches!(unavail_set.get(slot), Some(_)) {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots: graph.cardinality_slots,
                visits,
            };
        }
    }
    for cond in conditions {
        fill_cond_slots(&mut scratch, cond);
        if keys_summary::cond_links_bounded_unavail(scratch.slots.as_slice(), &graph, &unavail_set)
            == TargetCacheability::Uncacheable
        {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots: graph.cardinality_slots,
                visits,
            };
        }
    }
    TargetCacheSummary {
        bounded_ok: TargetCacheability::Cacheable,
        cardinality_slots: graph.cardinality_slots,
        visits,
    }
}
