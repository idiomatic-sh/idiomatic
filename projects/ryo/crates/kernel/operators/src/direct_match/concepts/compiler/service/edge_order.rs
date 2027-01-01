//! Cost-tiered edge hoisting and row-independence classification for VM emission.

use crate::direct_match::concepts::compiler_shape::schema::{
    EdgeCostTier, EdgeOrderKey, EdgePlaceState, EdgeRange, HoistEdgeInfo, HoistSummary,
    HoistSwapPlan, KahnScheduleInputs, KahnScheduleOutput, NodeSlotKey, NodeSlotSets, ReadyEdgeKey,
    RowIndepPlan, ShapeTree, SwapPair, TreeEdge, TreeNode,
};
use crate::direct_match::concepts::compiler_shape::types::CostBucket;
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_ir::schema::{JoinTarget, OpSpellingFilter, SlotTarget};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement, Navigation, Seal};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};
use std::mem;

/// Expands outgoing edges of `tree.nodes[cursor]` into `tree.nodes` and `tree.edges`.
pub(super) fn expand_tree_node(tree: &mut ShapeTree<'_>, cursor: Count) {
    let Some(shape) = tree.nodes.get(cursor.0).map(|node| node.shape) else {
        return;
    };
    let edge_start = tree.edges.len();
    let base_child = tree.nodes.len();
    tree.nodes.reserve(shape.edges.len());
    tree.edges.reserve(shape.edges.len());
    for (local_idx, edge) in shape.edges.iter().enumerate() {
        tree.edges.push(TreeEdge {
            edge,
            parent_node: cursor,
            target_node: Count(base_child + local_idx),
            local_idx: Count(local_idx),
        });
        tree.nodes.push(TreeNode {
            shape: &edge.target,
            edge_start: Count(0),
            edge_end: Count(0),
        });
    }
    let edge_end = tree.edges.len();
    if let Some(node) = tree.nodes.get_mut(cursor.0) {
        node.edge_start = Count(edge_start);
        node.edge_end = Count(edge_end);
    }
}

/// Flattens the tree rooted at `root` in BFS preorder.
fn build_shape_tree(root: &CompiledShape) -> ShapeTree<'_> {
    let mut tree = ShapeTree {
        nodes: Vec::with_capacity(8),
        edges: Vec::with_capacity(8),
    };
    tree.nodes.push(TreeNode {
        shape: root,
        edge_start: Count(0),
        edge_end: Count(0),
    });
    let mut cursor = 0_usize;
    while cursor < tree.nodes.len() {
        expand_tree_node(&mut tree, Count(cursor));
        cursor += 1;
    }
    tree
}

/// Returns [`Flag::Raised`] when multiple capturing edges must retain their relative window order.
fn preserve_capture_order_with_window(edges: &[CompiledEdge]) -> Flag {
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

/// Classifies `edge` into a static cost tier using precomputed O(1) bottom-up target summaries.
fn edge_cost_tier_from_summary(edge: &CompiledEdge, target: HoistSummary) -> EdgeCostTier {
    if matches!(edge.navigation, Navigation::Descendant) {
        if !matches!(edge.key, EdgeKey::Unkeyed) {
            return EdgeCostTier::KeyedSibling;
        }
        if matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))) {
            return EdgeCostTier::AbsentDescendantGuard;
        }
        return if target.has_positive_value_filter == Flag::Raised {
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
    let has_selective =
        target.has_local_filter == Flag::Raised || target.has_selective_filter == Flag::Raised;
    if !has_selective && target.has_absent_descendant == Flag::Raised {
        return EdgeCostTier::AbsentDescendantGuard;
    }
    if !has_selective && target.has_descendant == Flag::Raised {
        return if target.has_positive_value_filter == Flag::Raised {
            EdgeCostTier::SelectiveDescendantScan
        } else {
            EdgeCostTier::DescendantScan
        };
    }
    if !has_selective && target.touches_tokens == Flag::Raised {
        return EdgeCostTier::TokenScan;
    }
    if matches!(edge.key, EdgeKey::Unkeyed)
        && matches!(
            edge.navigation,
            Navigation::Parent | Navigation::Field(_) | Navigation::Child
        )
        && target.is_pure_node_chain == Flag::Raised
    {
        return EdgeCostTier::PureNodeGuard;
    }
    match edge.navigation {
        Navigation::Parent
        | Navigation::Field(_)
        | Navigation::Child
        | Navigation::Declaration
        | Navigation::Shadowed => {
            if has_selective {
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

/// Builds a window-preserving sort key for edge `local_idx` given its precomputed tier.
fn preserve_cap_order_key(
    local_idx: Count,
    edge: &CompiledEdge,
    raw_tier: EdgeCostTier,
) -> EdgeOrderKey {
    let is_cap = !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
        && edge.target.has_captures == Flag::Raised;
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
        original: local_idx,
    }
}

/// Builds a free cost-only sort key for edge `local_idx` given its precomputed tier.
const fn free_cap_order_key(local_idx: Count, raw_tier: EdgeCostTier) -> EdgeOrderKey {
    EdgeOrderKey {
        cap_bucket: CostBucket(0),
        tier: raw_tier,
        original: local_idx,
    }
}

/// Constructs an initial `HoistSummary` from `shape`'s direct local properties.
fn init_hoist_summary(shape: &CompiledShape) -> HoistSummary {
    let has_pos_val = !shape.source_one_of.is_empty()
        || !shape.tags.is_empty()
        || !matches!(shape.op_spellings, OpSpellingFilter::Any)
        || !shape.fact_tests.is_empty()
        || !shape.fact_or_tests.is_empty()
        || !shape.matches.is_empty();
    let has_local_filter = if has_pos_val || !shape.join_tests.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let is_pure_local = if shape.has_captures == Flag::Lowered
        && shape.fact_tests.is_empty()
        && shape.fact_or_tests.is_empty()
        && shape.join_tests.is_empty()
        && shape.element == MatchElement::Node
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    HoistSummary {
        has_local_filter,
        has_selective_filter: has_local_filter,
        has_descendant: Flag::Lowered,
        has_absent_descendant: Flag::Lowered,
        touches_tokens: if shape.element == MatchElement::Node {
            Flag::Lowered
        } else {
            Flag::Raised
        },
        is_pure_node_chain: is_pure_local,
        has_positive_value_filter: if has_pos_val {
            Flag::Raised
        } else {
            Flag::Lowered
        },
    }
}

/// Initializes direct per-node bound capture slot sets and join dependency slot sets.
fn init_node_slot_sets(tree: &ShapeTree<'_>) -> NodeSlotSets {
    let bound = tree
        .nodes
        .iter()
        .map(|node| match node.shape.capture {
            CaptureMode::Project => BTreeSet::from([Count(0)]),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => BTreeSet::from([slot]),
            CaptureMode::Local => BTreeSet::new(),
        })
        .collect();
    let deps = tree
        .nodes
        .iter()
        .map(|node| {
            node.shape
                .join_tests
                .iter()
                .filter_map(|join_test| match join_test.other {
                    JoinTarget::Slot(slot) => Some(slot),
                    JoinTarget::SelfCand => None,
                })
                .collect()
        })
        .collect();
    NodeSlotSets { bound, deps }
}

/// Computes bottom-up node summaries, edge cost tiers, and per-edge bound/dep sets in O(V + E).
fn compute_hoist_edge_info(tree: &ShapeTree<'_>) -> HoistEdgeInfo {
    let edge_count = tree.edges.len();
    let mut summaries: Vec<HoistSummary> = tree
        .nodes
        .iter()
        .map(|node| init_hoist_summary(node.shape))
        .collect();
    let NodeSlotSets {
        bound: mut node_pos_bound,
        deps: mut node_all_deps,
    } = init_node_slot_sets(tree);
    let mut tiers = vec![EdgeCostTier::PureNodeGuard; edge_count];
    let mut bounds: Vec<BTreeSet<Count>> = vec![BTreeSet::new(); edge_count];
    let mut deps: Vec<BTreeSet<Count>> = vec![BTreeSet::new(); edge_count];

    for (edge_idx, rec) in tree.edges.iter().enumerate().rev() {
        let edge_ref = rec.edge;
        let is_absent = matches!(edge_ref.seal, Seal::Absent | Seal::Count(Count(0)));
        let is_desc = matches!(edge_ref.navigation, Navigation::Descendant);
        let Some(&child) = summaries.get(rec.target_node.0) else {
            continue;
        };
        let tier = edge_cost_tier_from_summary(edge_ref, child);
        let Some(child_pos_bound) = node_pos_bound.get_mut(rec.target_node.0).map(mem::take) else {
            continue;
        };
        let Some(mut child_all_deps) = node_all_deps.get_mut(rec.target_node.0).map(mem::take)
        else {
            continue;
        };
        if let EdgeKey::Equal { owner, .. } = edge_ref.key {
            child_all_deps.extend([owner]);
        }
        if let Some(parent) = summaries.get_mut(rec.parent_node.0) {
            if !is_desc
                && edge_ref.target.element == MatchElement::Node
                && child.has_selective_filter == Flag::Raised
            {
                parent.has_selective_filter = Flag::Raised;
            }
            if is_desc || child.has_descendant == Flag::Raised {
                parent.has_descendant = Flag::Raised;
            }
            if (is_absent && (is_desc || child.has_descendant == Flag::Raised))
                || (!is_absent && child.has_absent_descendant == Flag::Raised)
            {
                parent.has_absent_descendant = Flag::Raised;
            }
            if matches!(
                edge_ref.navigation,
                Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
            ) || child.touches_tokens == Flag::Raised
            {
                parent.touches_tokens = Flag::Raised;
            }
            if !matches!(edge_ref.key, EdgeKey::Unkeyed)
                || !matches!(
                    edge_ref.navigation,
                    Navigation::Parent | Navigation::Field(_) | Navigation::Child
                )
                || child.is_pure_node_chain == Flag::Lowered
            {
                parent.is_pure_node_chain = Flag::Lowered;
            }
            if !is_absent && child.has_positive_value_filter == Flag::Raised {
                parent.has_positive_value_filter = Flag::Raised;
            }
        }
        if !is_absent && let Some(parent_bound) = node_pos_bound.get_mut(rec.parent_node.0) {
            parent_bound.extend(child_pos_bound.iter().copied());
        }
        if let Some(parent_deps) = node_all_deps.get_mut(rec.parent_node.0) {
            parent_deps.extend(child_all_deps.iter().copied());
        }
        if let Some(slot) = tiers.get_mut(edge_idx) {
            *slot = tier;
        }
        if tree
            .nodes
            .get(rec.parent_node.0)
            .is_some_and(|parent| parent.edge_end.0 - parent.edge_start.0 > 1)
        {
            if !is_absent && let Some(dst_bound) = bounds.get_mut(edge_idx) {
                *dst_bound = child_pos_bound;
            }
            if let Some(dst_deps) = deps.get_mut(edge_idx) {
                *dst_deps = child_all_deps;
            }
        }
    }
    HoistEdgeInfo {
        tiers,
        bounds,
        deps,
    }
}

/// Builds window-aware edge hoisting keys preserving relative order of multiple capturing edges.
fn build_kahn_keys_with_window(tree: &ShapeTree<'_>, tiers: &[EdgeCostTier]) -> Vec<EdgeOrderKey> {
    let preserve_flags: Vec<Flag> = tree
        .nodes
        .iter()
        .map(|node| {
            if node.edge_end.0 - node.edge_start.0 > 1 {
                preserve_capture_order_with_window(&node.shape.edges)
            } else {
                Flag::Lowered
            }
        })
        .collect();
    tree.edges
        .iter()
        .zip(tiers)
        .map(|(rec, &tier)| {
            if preserve_flags.get(rec.parent_node.0).copied() == Some(Flag::Raised) {
                preserve_cap_order_key(rec.local_idx, rec.edge, tier)
            } else {
                free_cap_order_key(rec.local_idx, tier)
            }
        })
        .collect()
}

/// Builds unconstrained cost-only edge hoisting keys for clauses without window operators.
fn build_kahn_keys_without_window(
    tree: &ShapeTree<'_>,
    tiers: &[EdgeCostTier],
) -> Vec<EdgeOrderKey> {
    tree.edges
        .iter()
        .zip(tiers)
        .map(|(rec, &tier)| free_cap_order_key(rec.local_idx, tier))
        .collect()
}

/// Builds predecessor/dependent graph inputs for all multi-edge nodes given precomputed `keys`.
fn build_kahn_graph(
    tree: &ShapeTree<'_>,
    info: &HoistEdgeInfo,
    keys: Vec<EdgeOrderKey>,
) -> KahnScheduleInputs {
    let edge_count = tree.edges.len();
    let mut producers: FxHashMap<NodeSlotKey, Vec<Count>> = FxHashMap::with_hasher(FxBuildHasher);
    for (parent_node, global_idx, slot) in tree.edges.iter().enumerate().zip(&info.bounds).flat_map(
        |((global_idx, rec), bound_set)| {
            bound_set
                .iter()
                .map(move |&slot| (rec.parent_node, Count(global_idx), slot))
        },
    ) {
        producers
            .entry(NodeSlotKey { parent_node, slot })
            .or_default()
            .push(global_idx);
    }
    let mut dependents = vec![Vec::new(); edge_count];
    let mut in_degree = vec![Count(0); edge_count];
    let mut seen_preds: FxHashSet<Count> = FxHashSet::with_hasher(FxBuildHasher);
    for (global_idx, rec) in tree.edges.iter().enumerate() {
        let (Some(deps_set), Some(bound_set)) =
            (info.deps.get(global_idx), info.bounds.get(global_idx))
        else {
            continue;
        };
        if deps_set.is_empty() {
            continue;
        }
        seen_preds.clear();
        let cur = Count(global_idx);
        deps_set
            .iter()
            .filter(|slot| bound_set.get(slot).is_none())
            .filter_map(|&slot| {
                producers.get(&NodeSlotKey {
                    parent_node: rec.parent_node,
                    slot,
                })
            })
            .flat_map(|list| list.iter().copied())
            .for_each(|pred| {
                if pred != cur && seen_preds.insert(pred) {
                    if let Some(list) = dependents.get_mut(pred.0) {
                        list.push(cur);
                    }
                    if let Some(deg) = in_degree.get_mut(global_idx) {
                        deg.0 += 1;
                    }
                }
            });
    }
    KahnScheduleInputs {
        keys,
        dependents,
        in_degree,
    }
}

/// Runs unified Kahn scheduling across all multi-edge nodes, returning per-node edge permutations.
fn run_kahn_schedule(tree: &ShapeTree<'_>, mut inputs: KahnScheduleInputs) -> KahnScheduleOutput {
    let edge_count = tree.edges.len();
    let is_multi = |node_idx: Count| {
        tree.nodes
            .get(node_idx.0)
            .is_some_and(|node| node.edge_end.0 - node.edge_start.0 > 1)
    };
    let mut ready: BinaryHeap<Reverse<ReadyEdgeKey>> = BinaryHeap::with_capacity(edge_count);
    for (global_idx, rec) in tree.edges.iter().enumerate() {
        if is_multi(rec.parent_node)
            && inputs.in_degree.get(global_idx).copied() == Some(Count(0))
            && let Some(&key) = inputs.keys.get(global_idx)
        {
            ready.push(Reverse(ReadyEdgeKey {
                parent_node: rec.parent_node,
                key,
            }));
        }
    }
    let mut placed = vec![EdgePlaceState::Pending; edge_count];
    let mut node_orders: Vec<Vec<Count>> = tree
        .nodes
        .iter()
        .map(|node| Vec::with_capacity((node.edge_end.0 - node.edge_start.0).saturating_sub(1)))
        .collect();
    let mut reordered_targets: Vec<Count> =
        tree.edges.iter().map(|edge| edge.target_node).collect();
    while let Some(Reverse(ReadyEdgeKey { parent_node, key })) = ready.pop() {
        let Some(edge_start) = tree.nodes.get(parent_node.0).map(|node| node.edge_start.0) else {
            continue;
        };
        let global_idx = edge_start + key.original.0;
        if let Some(state) = placed.get_mut(global_idx) {
            *state = EdgePlaceState::Placed;
        }
        if let Some(order) = node_orders.get_mut(parent_node.0) {
            let pos = order.len();
            order.push(key.original);
            if let (Some(dst), Some(rec)) = (
                reordered_targets.get_mut(edge_start + pos),
                tree.edges.get(global_idx),
            ) {
                *dst = rec.target_node;
            }
        }
        if let Some(dep_list) = inputs.dependents.get(global_idx) {
            dep_list.iter().copied().for_each(|dep| {
                if let Some(deg) = inputs.in_degree.get_mut(dep.0) {
                    deg.0 = deg.0.saturating_sub(1);
                    if deg.0 == 0
                        && let Some(&dep_key) = inputs.keys.get(dep.0)
                    {
                        ready.push(Reverse(ReadyEdgeKey {
                            parent_node,
                            key: dep_key,
                        }));
                    }
                }
            });
        }
    }
    for (global_idx, rec) in tree.edges.iter().enumerate() {
        if is_multi(rec.parent_node)
            && placed.get(global_idx).copied() == Some(EdgePlaceState::Pending)
            && let Some(order) = node_orders.get_mut(rec.parent_node.0)
        {
            let pos = order.len();
            order.push(rec.local_idx);
            if let Some(edge_start) = tree.nodes.get(rec.parent_node.0).map(|n| n.edge_start.0)
                && let Some(dst) = reordered_targets.get_mut(edge_start + pos)
            {
                *dst = rec.target_node;
            }
        }
    }
    KahnScheduleOutput {
        node_orders,
        reordered_targets,
    }
}

/// Decomposes per-node permutations into a flat immutable swap plan without nested loops.
fn decompose_orders_to_swaps(tree: &ShapeTree<'_>, output: KahnScheduleOutput) -> HoistSwapPlan {
    let KahnScheduleOutput {
        mut node_orders,
        reordered_targets,
    } = output;
    let mut swap_ranges = vec![
        EdgeRange {
            start: Count(0),
            end: Count(0),
        };
        tree.nodes.len()
    ];
    let mut swaps = Vec::with_capacity(tree.edges.len());
    let (mut node_idx, mut start, mut curr, mut node_swap_start) =
        (0_usize, 0_usize, 0_usize, 0_usize);
    while let Some(order) = node_orders.get_mut(node_idx) {
        if start >= order.len() {
            if let Some(range) = swap_ranges.get_mut(node_idx) {
                *range = EdgeRange {
                    start: Count(node_swap_start),
                    end: Count(swaps.len()),
                };
            }
            node_idx += 1;
            start = 0;
            curr = 0;
            node_swap_start = swaps.len();
            continue;
        }
        let cursor_pos = curr;
        if let Some(slot) = order.get_mut(cursor_pos) {
            let next = mem::replace(slot, Count(cursor_pos)).0;
            if next != start && next != cursor_pos {
                swaps.push(SwapPair {
                    lhs: Count(cursor_pos),
                    rhs: Count(next),
                });
                curr = next;
                continue;
            }
        }
        start += 1;
        curr = start;
    }
    HoistSwapPlan {
        edge_starts: tree.nodes.iter().map(|node| node.edge_start).collect(),
        edge_targets: reordered_targets,
        swap_ranges,
        swaps,
    }
}

/// Applies the recorded swap pairs in order to a single node's outgoing edges slice.
pub(super) fn apply_node_swaps(swaps: &[SwapPair], edges: &mut [CompiledEdge]) {
    for &pair in swaps {
        edges.swap(pair.lhs.0, pair.rhs.0);
    }
}

/// Applies the precomputed immutable swap plan to every multi-edge node of `shape` in place.
pub(super) fn apply_swap_plan(plan: &HoistSwapPlan, shape: &mut CompiledShape) {
    let mut stack: Vec<(Count, &mut CompiledShape)> = vec![(Count(0), shape)];
    while let Some((node_idx, cur)) = stack.pop() {
        let Some(&edge_start) = plan.edge_starts.get(node_idx.0) else {
            continue;
        };
        if let Some(&range) = plan.swap_ranges.get(node_idx.0)
            && let Some(node_swaps) = plan.swaps.get(range.start.0..range.end.0)
        {
            apply_node_swaps(node_swaps, &mut cur.edges);
        }
        let Some(target_slice) = plan
            .edge_targets
            .get(edge_start.0..edge_start.0 + cur.edges.len())
        else {
            continue;
        };
        stack.extend(
            cur.edges
                .iter_mut()
                .zip(target_slice.iter().copied())
                .rev()
                .map(|(edge, target_node)| (target_node, &mut edge.target)),
        );
    }
}

/// Reports whether `shape` or any descendant has at least two outgoing edges.
fn shape_has_multi_edge(mut shape: &CompiledShape) -> Flag {
    loop {
        match shape.edges.as_ref() {
            [] => return Flag::Lowered,
            [only] => shape = &only.target,
            [_, _, ..] => return Flag::Raised,
        }
    }
}

/// Hoists cheaper structural guard edges while preserving window-sensitive capture order.
pub(super) fn hoist_cheap_structural_guards_with_window(shape: &mut CompiledShape) {
    if shape_has_multi_edge(shape) == Flag::Lowered {
        return;
    }
    let plan = {
        let tree = build_shape_tree(shape);
        let info = compute_hoist_edge_info(&tree);
        let keys = build_kahn_keys_with_window(&tree, &info.tiers);
        let output = run_kahn_schedule(&tree, build_kahn_graph(&tree, &info, keys));
        decompose_orders_to_swaps(&tree, output)
    };
    apply_swap_plan(&plan, shape);
}

/// Hoists cheaper structural guard edges freely for clauses without window operators.
pub(super) fn hoist_cheap_structural_guards_without_window(shape: &mut CompiledShape) {
    if shape_has_multi_edge(shape) == Flag::Lowered {
        return;
    }
    let plan = {
        let tree = build_shape_tree(shape);
        let info = compute_hoist_edge_info(&tree);
        let keys = build_kahn_keys_without_window(&tree, &info.tiers);
        let output = run_kahn_schedule(&tree, build_kahn_graph(&tree, &info, keys));
        decompose_orders_to_swaps(&tree, output)
    };
    apply_swap_plan(&plan, shape);
}

/// Marks unkeyed edges whose subtrees depend on no outer capture slots as row-independent.
pub(super) fn mark_row_independent_edges(shape: &mut CompiledShape) {
    if shape.edges.is_empty() {
        return;
    }
    if let [only] = shape.edges.as_mut()
        && only.target.edges.is_empty()
    {
        if matches!(only.key, EdgeKey::Unkeyed) {
            let bound_slot = match only.target.capture {
                CaptureMode::Project => SlotTarget::Slot(Count(0)),
                CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => SlotTarget::Slot(slot),
                CaptureMode::Local => SlotTarget::Absent,
            };
            let self_contained = only.target.join_tests.iter().all(|jt| match jt.other {
                JoinTarget::Slot(slot) => bound_slot == SlotTarget::Slot(slot),
                JoinTarget::SelfCand => true,
            });
            if self_contained {
                only.row_independent = Flag::Raised;
            }
        }
        return;
    }
    let plan = {
        let tree = build_shape_tree(shape);
        let NodeSlotSets {
            bound: mut node_bound,
            deps: mut node_refs,
        } = init_node_slot_sets(&tree);
        let mut row_indep = vec![Flag::Lowered; tree.nodes.len()];
        for rec in tree.edges.iter().rev() {
            let Some(child_bound) = node_bound.get_mut(rec.target_node.0).map(mem::take) else {
                continue;
            };
            let Some(child_refs) = node_refs.get_mut(rec.target_node.0).map(mem::take) else {
                continue;
            };
            if matches!(rec.edge.key, EdgeKey::Unkeyed)
                && child_refs.is_subset(&child_bound)
                && let Some(flag) = row_indep.get_mut(rec.target_node.0)
            {
                *flag = Flag::Raised;
            }
            if let Some(parent_bound) = node_bound.get_mut(rec.parent_node.0) {
                parent_bound.extend(child_bound);
            }
            if let Some(parent_refs) = node_refs.get_mut(rec.parent_node.0) {
                parent_refs.extend(child_refs);
                if let EdgeKey::Equal { owner, .. } = rec.edge.key {
                    parent_refs.extend([owner]);
                }
            }
        }
        RowIndepPlan {
            edge_starts: tree.nodes.iter().map(|node| node.edge_start).collect(),
            edge_targets: tree.edges.iter().map(|edge| edge.target_node).collect(),
            row_indep,
        }
    };
    let mut stack: Vec<(Count, &mut CompiledShape)> = vec![(Count(0), shape)];
    while let Some((node_idx, cur)) = stack.pop() {
        let Some(&edge_start) = plan.edge_starts.get(node_idx.0) else {
            continue;
        };
        stack.extend(
            cur.edges
                .iter_mut()
                .enumerate()
                .filter_map(|(offset, edge)| {
                    let target_node = *plan.edge_targets.get(edge_start.0 + offset)?;
                    if plan.row_indep.get(target_node.0).copied() == Some(Flag::Raised) {
                        edge.row_independent = Flag::Raised;
                    }
                    Some((target_node, &mut edge.target))
                }),
        );
    }
}
