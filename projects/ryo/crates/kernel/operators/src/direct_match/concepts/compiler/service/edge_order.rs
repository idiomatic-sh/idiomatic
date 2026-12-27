//! Cost-tiered edge hoisting and row-independence classification for VM emission.

use super::super::types::CostBucket;
use super::super::types::local::{EdgeCostTier, EdgeOrderKey};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledJoinTest, JoinTarget, OpSpellingFilter,
};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement, Navigation, Seal};
use ryo_table::table::types::Count;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

/// Returns [`Flag::Raised`] if `shape` or any descendant edge accesses tokens.
fn shape_touches_tokens(shape: &CompiledShape) -> Flag {
    if shape.element != MatchElement::Node {
        return Flag::Raised;
    }
    let mut stack: Vec<&CompiledEdge> = shape.edges.iter().collect();
    while let Some(edge) = stack.pop() {
        if matches!(
            edge.navigation,
            Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
        ) || edge.target.element != MatchElement::Node
        {
            return Flag::Raised;
        }
        stack.extend(edge.target.edges.iter());
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `shape` has a selective local filter on the node itself.
fn shape_has_local_filter(shape: &CompiledShape) -> Flag {
    if !shape.source_one_of.is_empty()
        || !shape.tags.is_empty()
        || !matches!(shape.op_spellings, OpSpellingFilter::Any)
        || !shape.fact_tests.is_empty()
        || !shape.fact_or_tests.is_empty()
        || !shape.join_tests.is_empty()
        || !shape.matches.is_empty()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `shape` contains any descendant navigation edge.
fn shape_has_descendant(shape: &CompiledShape) -> Flag {
    let mut stack: Vec<&CompiledEdge> = shape.edges.iter().collect();
    while let Some(edge) = stack.pop() {
        if matches!(edge.navigation, Navigation::Descendant) {
            return Flag::Raised;
        }
        stack.extend(edge.target.edges.iter());
    }
    Flag::Lowered
}

/// Tracks whether the traversal has passed through an absent or zero-count edge.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AbsenceContext {
    /// No ancestor edge was absent or zero-count.
    Positive,
    /// At least one ancestor edge was absent or zero-count.
    InsideAbsent,
}

/// Returns [`Flag::Raised`] if `shape` contains an absent or zero-count descendant edge.
fn shape_has_absent_descendant(shape: &CompiledShape) -> Flag {
    let mut stack: Vec<(&CompiledEdge, AbsenceContext)> = shape
        .edges
        .iter()
        .map(|edge| (edge, AbsenceContext::Positive))
        .collect();
    while let Some((edge, ctx)) = stack.pop() {
        let next_ctx = if ctx == AbsenceContext::InsideAbsent
            || matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
        {
            AbsenceContext::InsideAbsent
        } else {
            AbsenceContext::Positive
        };
        if next_ctx == AbsenceContext::InsideAbsent
            && matches!(edge.navigation, Navigation::Descendant)
        {
            return Flag::Raised;
        }
        stack.extend(edge.target.edges.iter().map(|child| (child, next_ctx)));
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `shape` has a local or non-descendant node filter.
fn shape_has_selective_filter(shape: &CompiledShape) -> Flag {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if shape_has_local_filter(cur) == Flag::Raised {
            return Flag::Raised;
        }
        stack.extend(
            cur.edges
                .iter()
                .filter(|edge| {
                    !matches!(edge.navigation, Navigation::Descendant)
                        && edge.target.element == MatchElement::Node
                })
                .map(|edge| &edge.target),
        );
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `shape` locally satisfies pure node-chain constraints.
fn is_pure_node_local(shape: &CompiledShape) -> Flag {
    if shape.has_captures == Flag::Lowered
        && shape.fact_tests.is_empty()
        && shape.fact_or_tests.is_empty()
        && shape.join_tests.is_empty()
        && shape.element == MatchElement::Node
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `shape` is a pure unkeyed node-only guard chain.
fn is_pure_node_chain(shape: &CompiledShape) -> Flag {
    if is_pure_node_local(shape) == Flag::Lowered {
        return Flag::Lowered;
    }
    let mut stack: Vec<&CompiledEdge> = shape.edges.iter().collect();
    while let Some(child) = stack.pop() {
        if !matches!(child.key, EdgeKey::Unkeyed)
            || !matches!(
                child.navigation,
                Navigation::Parent | Navigation::Field(_) | Navigation::Child
            )
            || is_pure_node_local(&child.target) == Flag::Lowered
        {
            return Flag::Lowered;
        }
        stack.extend(child.target.edges.iter());
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if `shape` constrains a positive value filter locally or positively below.
fn shape_has_positive_value_filter(shape: &CompiledShape) -> Flag {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if !cur.source_one_of.is_empty()
            || !cur.tags.is_empty()
            || !matches!(cur.op_spellings, OpSpellingFilter::Any)
            || !cur.fact_tests.is_empty()
            || !cur.fact_or_tests.is_empty()
            || !cur.matches.is_empty()
        {
            return Flag::Raised;
        }
        stack.extend(
            cur.edges
                .iter()
                .filter(|edge| !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))))
                .map(|edge| &edge.target),
        );
    }
    Flag::Lowered
}

/// Classifies `edge` into a static cost tier for hoisting cheaper guards first.
fn edge_cost_tier(edge: &CompiledEdge) -> EdgeCostTier {
    if matches!(edge.navigation, Navigation::Descendant) {
        if !matches!(edge.key, EdgeKey::Unkeyed) {
            return EdgeCostTier::KeyedSibling;
        }
        if matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))) {
            return EdgeCostTier::AbsentDescendantGuard;
        }
        return if shape_has_positive_value_filter(&edge.target) == Flag::Raised {
            EdgeCostTier::SelectiveDescendantScan
        } else {
            EdgeCostTier::DescendantScan
        };
    }
    if matches!(
        edge.navigation,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
    ) || edge.target.element != MatchElement::Node
    {
        return EdgeCostTier::TokenScan;
    }
    let has_local = shape_has_local_filter(&edge.target) == Flag::Raised;
    let has_selective = has_local || shape_has_selective_filter(&edge.target) == Flag::Raised;
    if !has_selective && shape_has_absent_descendant(&edge.target) == Flag::Raised {
        return EdgeCostTier::AbsentDescendantGuard;
    }
    if !has_selective && shape_has_descendant(&edge.target) == Flag::Raised {
        return if shape_has_positive_value_filter(&edge.target) == Flag::Raised {
            EdgeCostTier::SelectiveDescendantScan
        } else {
            EdgeCostTier::DescendantScan
        };
    }
    if !has_selective && shape_touches_tokens(&edge.target) == Flag::Raised {
        return EdgeCostTier::TokenScan;
    }
    let pure_node_guard = matches!(edge.key, EdgeKey::Unkeyed)
        && matches!(
            edge.navigation,
            Navigation::Parent | Navigation::Field(_) | Navigation::Child
        )
        && is_pure_node_chain(&edge.target) == Flag::Raised;
    if pure_node_guard {
        return EdgeCostTier::PureNodeGuard;
    }
    match edge.navigation {
        Navigation::Parent
        | Navigation::Field(_)
        | Navigation::Child
        | Navigation::Declaration
        | Navigation::Shadowed => {
            if has_local || shape_has_selective_filter(&edge.target) == Flag::Raised {
                EdgeCostTier::SelectiveNodeField
            } else {
                EdgeCostTier::GeneralNodeField
            }
        }
        Navigation::Nearest | Navigation::Ancestor => {
            if edge.target.has_captures == Flag::Raised && !edge.target.edges.is_empty() {
                EdgeCostTier::StreamingAncestor
            } else {
                EdgeCostTier::AncestorGuard
            }
        }
        Navigation::After | Navigation::Before => {
            if matches!(edge.key, EdgeKey::Unkeyed) {
                EdgeCostTier::UnkeyedSibling
            } else {
                EdgeCostTier::KeyedSibling
            }
        }
        Navigation::Descendant => EdgeCostTier::DescendantScan,
        Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading => {
            EdgeCostTier::TokenScan
        }
    }
}

/// Collects all capture slots bound positively within `shape`.
fn collect_bound(shape: &CompiledShape, out: &mut BTreeSet<Count>) {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                out.extend([Count(0)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([slot]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(
            cur.edges
                .iter()
                .filter(|edge| !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))))
                .map(|edge| &edge.target),
        );
    }
}

/// Collects all external slot dependencies referenced by edge keys and joins under `edge`.
fn collect_deps(edge: &CompiledEdge, out: &mut BTreeSet<Count>) {
    let mut stack = vec![edge];
    while let Some(cur) = stack.pop() {
        if let EdgeKey::Equal { owner, .. } = cur.key {
            out.extend([owner]);
        }
        out.extend(
            cur.target
                .join_tests
                .iter()
                .filter_map(|join_test| match join_test.other {
                    JoinTarget::Slot(slot) => Some(slot),
                    JoinTarget::SelfCand => None,
                }),
        );
        stack.extend(cur.target.edges.iter());
    }
}

/// Removes slots bound within an edge from that edge's external dependency set.
fn remove_self_bound_deps(deps: &mut BTreeSet<Count>, bound: &BTreeSet<Count>) {
    deps.retain(|dep| !bound.contains(dep));
}

/// Computes per-edge bound slot sets and external dependency slot sets.
fn compute_edge_order_deps(edges: &[CompiledEdge]) -> (Vec<BTreeSet<Count>>, Vec<BTreeSet<Count>>) {
    let edge_count = edges.len();
    let mut bound = vec![BTreeSet::new(); edge_count];
    let mut deps = vec![BTreeSet::new(); edge_count];
    for (idx, edge) in edges.iter().enumerate() {
        if let (Some(edge_bound), Some(edge_deps)) = (bound.get_mut(idx), deps.get_mut(idx)) {
            if !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))) {
                collect_bound(&edge.target, edge_bound);
            }
            collect_deps(edge, edge_deps);
            remove_self_bound_deps(edge_deps, edge_bound);
        }
    }
    (bound, deps)
}

/// Static policy determining whether window-sensitive capture order must be preserved.
trait WindowHoistPolicy {
    /// Returns [`Flag::Raised`] when multiple capturing edges must retain their relative order.
    fn preserve_capture_order(edges: &[CompiledEdge]) -> Flag;
}

/// Window-aware edge hoisting policy.
struct WithWindow;

impl WindowHoistPolicy for WithWindow {
    fn preserve_capture_order(edges: &[CompiledEdge]) -> Flag {
        if edges
            .iter()
            .filter(|edge| {
                !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
                    && edge.target.has_captures == Flag::Raised
            })
            .count()
            > 1
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Unconstrained edge hoisting policy for clauses without window operators.
struct WithoutWindow;

impl WindowHoistPolicy for WithoutWindow {
    fn preserve_capture_order(_: &[CompiledEdge]) -> Flag {
        Flag::Lowered
    }
}

/// Static key-builder policy for cost-prioritized edge ordering.
trait EdgeOrderKeyPolicy {
    /// Builds the deterministic sort key for edge `idx`.
    fn key_for(idx: usize, edge: &CompiledEdge) -> EdgeOrderKey;
}

/// Edge ordering key policy that groups capturing edges to preserve window order.
struct PreserveCapKeyPolicy;

impl EdgeOrderKeyPolicy for PreserveCapKeyPolicy {
    fn key_for(idx: usize, edge: &CompiledEdge) -> EdgeOrderKey {
        let is_cap = !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
            && edge.target.has_captures == Flag::Raised;
        let raw_tier = edge_cost_tier(edge);
        let cap_bucket = if is_cap {
            1_u8
        } else if raw_tier >= EdgeCostTier::TokenScan {
            2_u8
        } else {
            0_u8
        };
        let tier = if cap_bucket == 1 {
            EdgeCostTier::DescendantScan
        } else {
            raw_tier
        };
        EdgeOrderKey {
            cap_bucket: CostBucket(cap_bucket),
            tier,
            original: Count(idx),
        }
    }
}

/// Edge ordering key policy that ranks all edges solely by static cost tier.
struct FreeCapKeyPolicy;

impl EdgeOrderKeyPolicy for FreeCapKeyPolicy {
    fn key_for(idx: usize, edge: &CompiledEdge) -> EdgeOrderKey {
        EdgeOrderKey {
            cap_bucket: CostBucket(0),
            tier: edge_cost_tier(edge),
            original: Count(idx),
        }
    }
}

/// Builds static ordering keys for all edges under policy `K`.
fn build_edge_order_keys<K>(edges: &[CompiledEdge]) -> Vec<EdgeOrderKey>
where
    K: EdgeOrderKeyPolicy,
{
    edges
        .iter()
        .enumerate()
        .map(|(idx, edge)| K::key_for(idx, edge))
        .collect()
}

/// Records all slots bound by edge `idx` into the `slot -> producer edges` map.
fn record_bound_producers(
    idx: usize,
    slots: &BTreeSet<Count>,
    producers: &mut FxHashMap<Count, Vec<usize>>,
) {
    for &slot in slots {
        producers.entry(slot).or_default().push(idx);
    }
}

/// Links unique predecessor edges for `idx` into `dependents` and `in_degree`.
fn link_edge_predecessors(
    idx: usize,
    edge_deps: &BTreeSet<Count>,
    producers: &FxHashMap<Count, Vec<usize>>,
    seen_preds: &mut FxHashSet<usize>,
    dependents: &mut [Vec<usize>],
    in_degree: &mut [usize],
) {
    seen_preds.clear();
    for &pred in edge_deps
        .iter()
        .filter_map(|slot| producers.get(slot))
        .flat_map(|list| list.iter())
    {
        if pred != idx && seen_preds.insert(pred) {
            if let Some(list) = dependents.get_mut(pred) {
                list.push(idx);
            }
            if let Some(deg) = in_degree.get_mut(idx) {
                *deg += 1;
            }
        }
    }
}

/// Decrements dependent in-degrees after placing `chosen` and pushes newly ready edges.
fn release_cost_dependents(
    chosen: usize,
    dependents: &[Vec<usize>],
    in_degree: &mut [usize],
    keys: &[EdgeOrderKey],
    ready: &mut BinaryHeap<Reverse<EdgeOrderKey>>,
) {
    let Some(list) = dependents.get(chosen) else {
        return;
    };
    for &dep in list {
        if let Some(deg) = in_degree.get_mut(dep) {
            *deg = deg.saturating_sub(1);
            if *deg == 0
                && let Some(&key) = keys.get(dep)
            {
                ready.push(Reverse(key));
            }
        }
    }
}

/// Placement state of an edge during topological scheduling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgePlaceState {
    /// Edge has not been placed into the output order yet.
    Pending,
    /// Edge has already been placed into the output order.
    Placed,
}

/// Reorders `edges` in place according to a cost-prioritized topological schedule.
fn reorder_edges_by_cost<P>(edges: &mut [CompiledEdge])
where
    P: WindowHoistPolicy,
{
    let edge_count = edges.len();
    let keys = if P::preserve_capture_order(edges) == Flag::Raised {
        build_edge_order_keys::<PreserveCapKeyPolicy>(edges)
    } else {
        build_edge_order_keys::<FreeCapKeyPolicy>(edges)
    };
    let (bound, deps) = compute_edge_order_deps(edges);
    let mut producers: FxHashMap<Count, Vec<usize>> = FxHashMap::default();
    for (idx, edge_bound) in bound.iter().enumerate() {
        record_bound_producers(idx, edge_bound, &mut producers);
    }
    let mut dependents = vec![Vec::new(); edge_count];
    let mut in_degree = vec![0_usize; edge_count];
    let mut seen_preds = FxHashSet::default();
    for (idx, edge_deps) in deps.iter().enumerate() {
        link_edge_predecessors(
            idx,
            edge_deps,
            &producers,
            &mut seen_preds,
            &mut dependents,
            &mut in_degree,
        );
    }
    let mut ready: BinaryHeap<Reverse<EdgeOrderKey>> = BinaryHeap::with_capacity(edge_count);
    for (idx, &deg) in in_degree.iter().enumerate() {
        if deg == 0
            && let Some(&key) = keys.get(idx)
        {
            ready.push(Reverse(key));
        }
    }
    let mut placed = vec![EdgePlaceState::Pending; edge_count];
    let mut order = Vec::with_capacity(edge_count);
    while let Some(Reverse(key)) = ready.pop() {
        let chosen = key.original.0;
        if let Some(slot) = placed.get_mut(chosen) {
            *slot = EdgePlaceState::Placed;
        }
        order.push(chosen);
        release_cost_dependents(chosen, &dependents, &mut in_degree, &keys, &mut ready);
    }
    if order.len() < edge_count {
        for (idx, &state) in placed.iter().enumerate() {
            if state == EdgePlaceState::Pending {
                order.push(idx);
            }
        }
    }
    for start in 0..edge_count {
        apply_permutation_cycle(edges, &mut order, start);
    }
}

/// Rotates one unvisited permutation cycle starting at `start` in place, marking each visited
/// index fixed so total swaps across all starts are bounded by `edges.len()`.
fn apply_permutation_cycle(edges: &mut [CompiledEdge], order: &mut [usize], start: usize) {
    let mut curr = start;
    while let Some(&next) = order.get(curr) {
        if let Some(slot) = order.get_mut(curr) {
            *slot = curr;
        }
        if next == start || next == curr {
            break;
        }
        edges.swap(curr, next);
        curr = next;
    }
}

/// Iteratively hoists cheaper structural guard edges ahead of expensive scans under policy `P`.
fn hoist_cheap_structural_guards_with<P>(shape: &mut CompiledShape)
where
    P: WindowHoistPolicy,
{
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if cur.edges.len() > 1 {
            reorder_edges_by_cost::<P>(&mut cur.edges);
        }
        stack.extend(cur.edges.iter_mut().rev().map(|edge| &mut edge.target));
    }
}

/// Hoists cheaper structural guard edges while preserving window-sensitive capture order.
pub(super) fn hoist_cheap_structural_guards_with_window(shape: &mut CompiledShape) {
    hoist_cheap_structural_guards_with::<WithWindow>(shape);
}

/// Hoists cheaper structural guard edges freely for clauses without window operators.
pub(super) fn hoist_cheap_structural_guards_without_window(shape: &mut CompiledShape) {
    hoist_cheap_structural_guards_with::<WithoutWindow>(shape);
}

/// Collects every slot captured anywhere inside `shape` regardless of seal.
fn collect_inner_slots(shape: &CompiledShape, out: &mut BTreeSet<Count>) {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                out.extend([Count(0)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([slot]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(cur.edges.iter().map(|edge| &edge.target));
    }
}

/// Returns [`Flag::Raised`] if any join test in `tests` references a slot outside `inner`.
fn join_tests_use_outer(tests: &[CompiledJoinTest], inner: &BTreeSet<Count>) -> Flag {
    if tests.iter().any(|join_test| match join_test.other {
        JoinTarget::Slot(slot) => !inner.contains(&slot),
        JoinTarget::SelfCand => false,
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Pushes child shapes onto `stack`, returning [`Flag::Raised`] if any edge key uses an outer slot.
fn push_edges_checking_outer<'a>(
    edges: &'a [CompiledEdge],
    inner: &BTreeSet<Count>,
    stack: &mut Vec<&'a CompiledShape>,
) -> Flag {
    for edge in edges {
        if let EdgeKey::Equal { owner, .. } = edge.key
            && !inner.contains(&owner)
        {
            return Flag::Raised;
        }
        stack.push(&edge.target);
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `shape` references any capture slot outside `inner`.
fn uses_outer_slot(shape: &CompiledShape, inner: &BTreeSet<Count>) -> Flag {
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if join_tests_use_outer(&cur.join_tests, inner) == Flag::Raised {
            return Flag::Raised;
        }
        if push_edges_checking_outer(&cur.edges, inner, &mut stack) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Marks unkeyed edges whose subtrees depend on no outer capture slots as row-independent.
pub(super) fn mark_row_independent_edges(shape: &mut CompiledShape) {
    let mut inner = BTreeSet::new();
    let mut stack: Vec<&mut CompiledEdge> = shape.edges.iter_mut().rev().collect();
    while let Some(edge) = stack.pop() {
        if matches!(edge.key, EdgeKey::Unkeyed) {
            inner.clear();
            collect_inner_slots(&edge.target, &mut inner);
            if uses_outer_slot(&edge.target, &inner) == Flag::Lowered {
                edge.row_independent = Flag::Raised;
            }
        }
        stack.extend(edge.target.edges.iter_mut().rev());
    }
}
