//! Cost-tiered edge hoisting and row-independence classification for VM emission.

use super::super::types::CostBucket;
use super::super::types::local::{EdgeCostTier, EdgeOrderKey};
use crate::direct_match::concepts::vm_ir::schema::{JoinTarget, OpSpellingFilter};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{CaptureMode, EdgeKey, MatchElement, Navigation, Seal};
use ryo_table::table::types::Count;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};
use std::mem;

/// Flattened BFS node entry recording a shape and its outgoing edge slice range.
struct TreeNode<'a> {
    /// Borrowed shape at this tree node.
    shape: &'a CompiledShape,
    /// Start index in `edges` for this node's outgoing edges.
    edge_start: usize,
    /// Exclusive end index in `edges` for this node's outgoing edges.
    edge_end: usize,
}

/// Flattened BFS edge entry linking a parent `TreeNode` to its target `TreeNode`.
struct TreeEdge<'a> {
    /// Borrowed edge from the shape tree.
    edge: &'a CompiledEdge,
    /// Index of the parent node in `nodes`.
    parent_node: usize,
    /// Index of the target node in `nodes`.
    target_node: usize,
    /// Ordinal index of this edge inside `parent.shape.edges`.
    local_idx: usize,
}

/// Shared BFS arena flattening a `CompiledShape` tree once in O(V + E) time.
struct ShapeTree<'a> {
    /// Nodes in BFS preorder (parents strictly precede children).
    nodes: Vec<TreeNode<'a>>,
    /// Directed edges linking parent to target nodes.
    edges: Vec<TreeEdge<'a>>,
}

impl<'a> ShapeTree<'a> {
    /// Expands outgoing edges of `nodes[cursor]` into `self.nodes` and `self.edges`.
    fn expand_node(&mut self, cursor: usize) {
        let Some(shape) = self.nodes.get(cursor).map(|node| node.shape) else {
            return;
        };
        let edge_start = self.edges.len();
        let base_child = self.nodes.len();
        self.nodes.reserve(shape.edges.len());
        self.edges.reserve(shape.edges.len());
        for (local_idx, edge) in shape.edges.iter().enumerate() {
            self.edges.push(TreeEdge {
                edge,
                parent_node: cursor,
                target_node: base_child + local_idx,
                local_idx,
            });
            self.nodes.push(TreeNode {
                shape: &edge.target,
                edge_start: 0,
                edge_end: 0,
            });
        }
        let edge_end = self.edges.len();
        if let Some(node) = self.nodes.get_mut(cursor) {
            node.edge_start = edge_start;
            node.edge_end = edge_end;
        }
    }

    /// Flattens the tree rooted at `root` in BFS preorder.
    fn from_root(root: &'a CompiledShape) -> Self {
        let mut tree = Self {
            nodes: Vec::with_capacity(8),
            edges: Vec::with_capacity(8),
        };
        tree.nodes.push(TreeNode {
            shape: root,
            edge_start: 0,
            edge_end: 0,
        });
        let mut cursor = 0_usize;
        while cursor < tree.nodes.len() {
            tree.expand_node(cursor);
            cursor += 1;
        }
        tree
    }
}

/// Bottom-up boolean summary of a `CompiledShape` subtree computed once in O(V + E) time.
#[derive(Clone, Copy)]
struct HoistSummary {
    /// Raised if `shape` itself has a selective local filter.
    has_local_filter: Flag,
    /// Raised if `shape` or any non-descendant node subtree has a selective filter.
    has_selective_filter: Flag,
    /// Raised if `shape` contains any descendant navigation edge below it.
    has_descendant: Flag,
    /// Raised if `shape` contains any absent/zero-count descendant edge below it.
    has_absent_descendant: Flag,
    /// Raised if `shape` or any descendant edge accesses tokens.
    touches_tokens: Flag,
    /// Raised if `shape` is a pure unkeyed node-only guard chain.
    is_pure_node_chain: Flag,
    /// Raised if `shape` constrains a positive value filter locally or positively below.
    has_positive_value_filter: Flag,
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
    local_idx: usize,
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
        original: Count(local_idx),
    }
}

/// Builds a free cost-only sort key for edge `local_idx` given its precomputed tier.
const fn free_cap_order_key(local_idx: usize, raw_tier: EdgeCostTier) -> EdgeOrderKey {
    EdgeOrderKey {
        cap_bucket: CostBucket(0),
        tier: raw_tier,
        original: Count(local_idx),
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

/// Placement state of an edge during topological scheduling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgePlaceState {
    /// Edge has not been placed into the output order yet.
    Pending,
    /// Edge has already been placed into the output order.
    Placed,
}

/// Precomputed swap plan applying every multi-edge node's permutation in one linear pass.
struct HoistSwapPlan {
    /// Per-node edge range starts (matching BFS node indices) for mapping child nodes.
    edge_starts: Vec<usize>,
    /// Target BFS node index for each global edge index (swapped in place during application).
    edge_targets: Vec<usize>,
    /// Per-node `(start, end)` slice bounds inside `swaps`.
    swap_ranges: Vec<(usize, usize)>,
    /// Flattened `(lhs, rhs)` swap pairs applied in order to `cur.edges`.
    swaps: Vec<(usize, usize)>,
}

/// Per-edge bottom-up tiers and slot dependency sets derived from a [`ShapeTree`].
struct HoistEdgeInfo {
    /// Precomputed static cost tier per global edge.
    tiers: Vec<EdgeCostTier>,
    /// Positively bound slots per multi-edge parent's outgoing edge.
    bounds: Vec<BTreeSet<Count>>,
    /// Referenced dependency slots per multi-edge parent's outgoing edge.
    deps: Vec<BTreeSet<Count>>,
}

/// Initializes direct per-node bound capture slot sets and join dependency slot sets.
fn init_node_slot_sets(tree: &ShapeTree<'_>) -> (Vec<BTreeSet<Count>>, Vec<BTreeSet<Count>>) {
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
    (bound, deps)
}

/// Computes bottom-up node summaries, edge cost tiers, and per-edge bound/dep sets in O(V + E).
fn compute_hoist_edge_info(tree: &ShapeTree<'_>) -> HoistEdgeInfo {
    let edge_count = tree.edges.len();
    let mut summaries: Vec<HoistSummary> = tree
        .nodes
        .iter()
        .map(|node| init_hoist_summary(node.shape))
        .collect();
    let (mut node_pos_bound, mut node_all_deps) = init_node_slot_sets(tree);
    let mut tiers = vec![EdgeCostTier::PureNodeGuard; edge_count];
    let mut bounds: Vec<BTreeSet<Count>> = vec![BTreeSet::new(); edge_count];
    let mut deps: Vec<BTreeSet<Count>> = vec![BTreeSet::new(); edge_count];

    for (edge_idx, rec) in tree.edges.iter().enumerate().rev() {
        let edge_ref = rec.edge;
        let is_absent = matches!(edge_ref.seal, Seal::Absent | Seal::Count(Count(0)));
        let is_desc = matches!(edge_ref.navigation, Navigation::Descendant);
        let Some(&child) = summaries.get(rec.target_node) else {
            continue;
        };
        let tier = edge_cost_tier_from_summary(edge_ref, child);
        let Some(child_pos_bound) = node_pos_bound.get_mut(rec.target_node).map(mem::take) else {
            continue;
        };
        let Some(mut child_all_deps) = node_all_deps.get_mut(rec.target_node).map(mem::take) else {
            continue;
        };
        if let EdgeKey::Equal { owner, .. } = edge_ref.key {
            child_all_deps.extend([owner]);
        }
        if let Some(parent) = summaries.get_mut(rec.parent_node) {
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
        if !is_absent && let Some(parent_bound) = node_pos_bound.get_mut(rec.parent_node) {
            parent_bound.extend(child_pos_bound.iter().copied());
        }
        if let Some(parent_deps) = node_all_deps.get_mut(rec.parent_node) {
            parent_deps.extend(child_all_deps.iter().copied());
        }
        if let Some(slot) = tiers.get_mut(edge_idx) {
            *slot = tier;
        }
        if tree
            .nodes
            .get(rec.parent_node)
            .is_some_and(|parent| parent.edge_end - parent.edge_start > 1)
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

/// Priority keys and dependency graph inputs prepared for unified Kahn edge scheduling.
struct KahnScheduleInputs {
    /// Deterministic priority key per global edge.
    keys: Vec<EdgeOrderKey>,
    /// Dependent global edge indices for each producer edge.
    dependents: Vec<Vec<usize>>,
    /// Unsatisfied predecessor counts per global edge.
    in_degree: Vec<usize>,
}

/// Builds priority keys and predecessor/dependent lists for all multi-edge nodes.
fn build_kahn_inputs<P>(tree: &ShapeTree<'_>, info: &HoistEdgeInfo) -> KahnScheduleInputs
where
    P: WindowHoistPolicy,
{
    let edge_count = tree.edges.len();
    let preserve_flags: Vec<Flag> = tree
        .nodes
        .iter()
        .map(|node| {
            if node.edge_end - node.edge_start > 1 {
                P::preserve_capture_order(&node.shape.edges)
            } else {
                Flag::Lowered
            }
        })
        .collect();
    let keys: Vec<EdgeOrderKey> = tree
        .edges
        .iter()
        .zip(&info.tiers)
        .map(|(rec, &tier)| {
            if preserve_flags.get(rec.parent_node).copied() == Some(Flag::Raised) {
                preserve_cap_order_key(rec.local_idx, rec.edge, tier)
            } else {
                free_cap_order_key(rec.local_idx, tier)
            }
        })
        .collect();
    let mut producers: FxHashMap<(usize, Count), Vec<usize>> = FxHashMap::default();
    for (parent_node, global_idx, slot) in tree.edges.iter().enumerate().zip(&info.bounds).flat_map(
        |((global_idx, rec), bound_set)| {
            bound_set
                .iter()
                .map(move |&slot| (rec.parent_node, global_idx, slot))
        },
    ) {
        producers
            .entry((parent_node, slot))
            .or_default()
            .push(global_idx);
    }
    let mut dependents = vec![Vec::new(); edge_count];
    let mut in_degree = vec![0_usize; edge_count];
    let mut seen_preds: FxHashSet<usize> = FxHashSet::default();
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
        deps_set
            .iter()
            .filter(|slot| bound_set.get(slot).is_none())
            .filter_map(|&slot| producers.get(&(rec.parent_node, slot)))
            .flat_map(|list| list.iter().copied())
            .for_each(|pred| {
                if pred != global_idx && seen_preds.insert(pred) {
                    if let Some(list) = dependents.get_mut(pred) {
                        list.push(global_idx);
                    }
                    if let Some(deg) = in_degree.get_mut(global_idx) {
                        *deg += 1;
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
fn run_kahn_schedule(tree: &ShapeTree<'_>, mut inputs: KahnScheduleInputs) -> Vec<Vec<usize>> {
    let edge_count = tree.edges.len();
    let is_multi = |node_idx: usize| {
        tree.nodes
            .get(node_idx)
            .is_some_and(|node| node.edge_end - node.edge_start > 1)
    };
    let mut ready: BinaryHeap<Reverse<(usize, EdgeOrderKey)>> =
        BinaryHeap::with_capacity(edge_count);
    for (global_idx, rec) in tree.edges.iter().enumerate() {
        if is_multi(rec.parent_node)
            && inputs.in_degree.get(global_idx).copied() == Some(0)
            && let Some(&key) = inputs.keys.get(global_idx)
        {
            ready.push(Reverse((rec.parent_node, key)));
        }
    }
    let mut placed = vec![EdgePlaceState::Pending; edge_count];
    let mut node_orders: Vec<Vec<usize>> = tree
        .nodes
        .iter()
        .map(|node| Vec::with_capacity((node.edge_end - node.edge_start).saturating_sub(1)))
        .collect();
    while let Some(Reverse((parent_node, key))) = ready.pop() {
        let Some(edge_start) = tree.nodes.get(parent_node).map(|node| node.edge_start) else {
            continue;
        };
        let global_idx = edge_start + key.original.0;
        if let Some(state) = placed.get_mut(global_idx) {
            *state = EdgePlaceState::Placed;
        }
        if let Some(order) = node_orders.get_mut(parent_node) {
            order.push(key.original.0);
        }
        if let Some(dep_list) = inputs.dependents.get(global_idx) {
            dep_list.iter().copied().for_each(|dep| {
                if let Some(deg) = inputs.in_degree.get_mut(dep) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0
                        && let Some(&dep_key) = inputs.keys.get(dep)
                    {
                        ready.push(Reverse((parent_node, dep_key)));
                    }
                }
            });
        }
    }
    for (global_idx, rec) in tree.edges.iter().enumerate() {
        if is_multi(rec.parent_node)
            && placed.get(global_idx).copied() == Some(EdgePlaceState::Pending)
            && let Some(order) = node_orders.get_mut(rec.parent_node)
        {
            order.push(rec.local_idx);
        }
    }
    node_orders
}

/// Decomposes per-node permutations into a flat swap plan without nested loops.
fn decompose_orders_to_swaps(
    tree: &ShapeTree<'_>,
    mut node_orders: Vec<Vec<usize>>,
) -> HoistSwapPlan {
    let mut swap_ranges = vec![(0_usize, 0_usize); tree.nodes.len()];
    let mut swaps = Vec::with_capacity(tree.edges.len());
    let (mut node_idx, mut start, mut curr, mut node_swap_start) =
        (0_usize, 0_usize, 0_usize, 0_usize);
    while let Some(order) = node_orders.get_mut(node_idx) {
        if start >= order.len() {
            if let Some(range) = swap_ranges.get_mut(node_idx) {
                *range = (node_swap_start, swaps.len());
            }
            node_idx += 1;
            start = 0;
            curr = 0;
            node_swap_start = swaps.len();
            continue;
        }
        let cursor_pos = curr;
        if let Some(slot) = order.get_mut(cursor_pos) {
            let next = mem::replace(slot, cursor_pos);
            if next != start && next != cursor_pos {
                swaps.push((cursor_pos, next));
                curr = next;
                continue;
            }
        }
        start += 1;
        curr = start;
    }
    HoistSwapPlan {
        edge_starts: tree.nodes.iter().map(|node| node.edge_start).collect(),
        edge_targets: tree.edges.iter().map(|edge| edge.target_node).collect(),
        swap_ranges,
        swaps,
    }
}

impl HoistSwapPlan {
    /// Applies the recorded swaps for `node_idx` to `edges` and `self.edge_targets` in lockstep.
    fn apply_node_swaps(&mut self, node_idx: usize, edge_start: usize, edges: &mut [CompiledEdge]) {
        let (Some(&(swap_start, swap_end)), Some(target_slice)) = (
            self.swap_ranges.get(node_idx),
            self.edge_targets
                .get_mut(edge_start..edge_start + edges.len()),
        ) else {
            return;
        };
        let Some(node_swaps) = self.swaps.get(swap_start..swap_end) else {
            return;
        };
        for &(lhs_idx, rhs_idx) in node_swaps {
            edges.swap(lhs_idx, rhs_idx);
            target_slice.swap(lhs_idx, rhs_idx);
        }
    }

    /// Applies the precomputed swaps to every multi-edge node of `shape` in place.
    fn apply(&mut self, shape: &mut CompiledShape) {
        let mut stack: Vec<(usize, &mut CompiledShape)> = vec![(0, shape)];
        while let Some((node_idx, cur)) = stack.pop() {
            let Some(&edge_start) = self.edge_starts.get(node_idx) else {
                continue;
            };
            self.apply_node_swaps(node_idx, edge_start, &mut cur.edges);
            let Some(target_slice) = self
                .edge_targets
                .get(edge_start..edge_start + cur.edges.len())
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
}

/// Hoists cheaper structural guard edges while preserving window-sensitive capture order.
pub(super) fn hoist_cheap_structural_guards_with_window(shape: &mut CompiledShape) {
    let mut plan = {
        let tree = ShapeTree::from_root(shape);
        let info = compute_hoist_edge_info(&tree);
        let orders = run_kahn_schedule(&tree, build_kahn_inputs::<WithWindow>(&tree, &info));
        decompose_orders_to_swaps(&tree, orders)
    };
    plan.apply(shape);
}

/// Hoists cheaper structural guard edges freely for clauses without window operators.
pub(super) fn hoist_cheap_structural_guards_without_window(shape: &mut CompiledShape) {
    let mut plan = {
        let tree = ShapeTree::from_root(shape);
        let info = compute_hoist_edge_info(&tree);
        let orders = run_kahn_schedule(&tree, build_kahn_inputs::<WithoutWindow>(&tree, &info));
        decompose_orders_to_swaps(&tree, orders)
    };
    plan.apply(shape);
}

/// Marks unkeyed edges whose subtrees depend on no outer capture slots as row-independent.
pub(super) fn mark_row_independent_edges(shape: &mut CompiledShape) {
    let (edge_starts, edge_targets, row_indep) = {
        let tree = ShapeTree::from_root(shape);
        let (mut node_bound, mut node_refs) = init_node_slot_sets(&tree);
        let mut row_indep = vec![Flag::Lowered; tree.nodes.len()];
        for rec in tree.edges.iter().rev() {
            let Some(child_bound) = node_bound.get_mut(rec.target_node).map(mem::take) else {
                continue;
            };
            let Some(child_refs) = node_refs.get_mut(rec.target_node).map(mem::take) else {
                continue;
            };
            if matches!(rec.edge.key, EdgeKey::Unkeyed)
                && child_refs.is_subset(&child_bound)
                && let Some(flag) = row_indep.get_mut(rec.target_node)
            {
                *flag = Flag::Raised;
            }
            if let Some(parent_bound) = node_bound.get_mut(rec.parent_node) {
                parent_bound.extend(child_bound);
            }
            if let Some(parent_refs) = node_refs.get_mut(rec.parent_node) {
                parent_refs.extend(child_refs);
                if let EdgeKey::Equal { owner, .. } = rec.edge.key {
                    parent_refs.extend([owner]);
                }
            }
        }
        (
            tree.nodes
                .iter()
                .map(|node| node.edge_start)
                .collect::<Vec<_>>(),
            tree.edges
                .iter()
                .map(|edge| edge.target_node)
                .collect::<Vec<_>>(),
            row_indep,
        )
    };
    let mut stack: Vec<(usize, &mut CompiledShape)> = vec![(0, shape)];
    while let Some((node_idx, cur)) = stack.pop() {
        let Some(&edge_start) = edge_starts.get(node_idx) else {
            continue;
        };
        stack.extend(
            cur.edges
                .iter_mut()
                .enumerate()
                .filter_map(|(offset, edge)| {
                    let target_node = *edge_targets.get(edge_start + offset)?;
                    if row_indep.get(target_node).copied() == Some(Flag::Raised) {
                        edge.row_independent = Flag::Raised;
                    }
                    Some((target_node, &mut edge.target))
                }),
        );
    }
}
