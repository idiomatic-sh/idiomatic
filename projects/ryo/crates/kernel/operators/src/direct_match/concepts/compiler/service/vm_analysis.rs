//! Static VM lowering analysis classify: execution strategy, token scope, dynamic needles, and fact cost ranks.

use super::super::types::{ExportCaps, FactRank, TokenScopeNeed};
use super::classify;
use crate::direct_match::concepts::vm_ir::ops::{DescLowerBound, DescUpperBound};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CompiledJoinTest, DescAncDepth, DynNeedleTarget, JoinAffix, JoinTarget,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use rustc_hash::FxHashSet;
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchElement, MatchProperty, Navigation, Seal,
};

/// Resolves the VM axis execution mode from a seal and capture-export capability.
pub(super) fn resolve_axis_exec(
    seal: Seal,
    export: ExportCaps,
) -> Result<AxisExec, DirectCompileError> {
    let to_u32 = |count: Count| {
        u32::try_from(count.0)
            .ok()
            .ok_or(DirectCompileError::InvalidCapture)
    };
    Ok(match (seal, export) {
        (Seal::Absent | Seal::Count(Count(0)), _) => AxisExec::ProbeAbsent,
        (Seal::Exists | Seal::First | Seal::Last, ExportCaps::Probe) => AxisExec::ProbeExists,
        (Seal::Count(count), ExportCaps::Probe) => AxisExec::ProbeCount(to_u32(count)?),
        (Seal::MoreThan(count), ExportCaps::Probe) => AxisExec::ProbeMoreThan(to_u32(count)?),
        (Seal::Exists, ExportCaps::Export) => AxisExec::StreamExists,
        (Seal::First, ExportCaps::Export) => AxisExec::StreamFirst,
        (Seal::Last, ExportCaps::Export) => AxisExec::CollectLast,
        (Seal::Count(count), ExportCaps::Export) => AxisExec::CollectCount(to_u32(count)?),
        (Seal::MoreThan(count), ExportCaps::Export) => AxisExec::CollectMoreThan(to_u32(count)?),
    })
}

/// Determines which tokens a shape requires visible during child or descendant traversal.
pub(super) fn token_scope_need(shape: &CompiledShape) -> TokenScopeNeed {
    if shape.uses_index == Flag::Raised
        || shape.edges.iter().any(|edge| {
            matches!(
                edge.navigation,
                Navigation::After
                    | Navigation::Before
                    | Navigation::Prev
                    | Navigation::Next
                    | Navigation::Leading
            )
        })
    {
        TokenScopeNeed::All
    } else if shape
        .edges
        .iter()
        .any(|edge| edge.navigation == Navigation::Prior)
    {
        TokenScopeNeed::SignificantOnly
    } else {
        TokenScopeNeed::Filtered
    }
}

/// Flattened node record for single-pass O(V + E) cacheability analysis.
struct CacheNode<'a> {
    /// Borrowed shape at this tree node.
    shape: &'a CompiledShape,
    /// Capture slot bound directly on this node, if any.
    bound_slot: Option<Count>,
    /// Raised when this node lies beneath a bounded quantifier (`First`/`Last`/`Count`/`MoreThan`).
    under_bounded: Flag,
    /// Start index in `edges` for this node's outgoing edges.
    edge_start: usize,
    /// Exclusive end index in `edges` for this node's outgoing edges.
    edge_end: usize,
    /// Raised if this node or any positive-binding descendant binds the target `sibling` slot.
    binds_sibling_pos: Flag,
}

/// Flattened edge record linking a parent `CacheNode` to its target `CacheNode`.
struct CacheEdge {
    /// Index of the parent node in `nodes`.
    parent_node: usize,
    /// Index of the target node in `nodes`.
    target_node: usize,
    /// Raised if the edge can positively bind captures (`bind_seal == Raised`).
    binds_pos: Flag,
    /// Raised if the edge is a non-binding cardinality probe (`Absent` or captureless `Count`/`MoreThan`).
    is_probe_cardinality: Flag,
    /// Owner slot referenced by `EdgeKey::Equal`, if any.
    owner_slot: Option<Count>,
}

/// Returns the direct capture slot bound on `shape`, if any.
const fn direct_bound_slot(shape: &CompiledShape) -> Option<Count> {
    match shape.capture {
        CaptureMode::Project => Some(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
        CaptureMode::Local => None,
    }
}

/// Monotone fixed-point closure of skipped tree nodes and skipped producer slots.
struct SkipClosure {
    /// Per-node skip flag indexed by `CacheGraph::nodes`.
    nodes: Vec<Flag>,
    /// Capture slots bound inside skipped subtrees.
    slots: FxHashSet<Count>,
}

/// Flattened tree arena and dependency index for O(V + E) cacheability analysis.
struct CacheGraph<'a> {
    /// Nodes collected in BFS preorder (parents always precede children).
    nodes: Vec<CacheNode<'a>>,
    /// Directed edges linking parent to child nodes.
    edges: Vec<CacheEdge>,
    /// All capture slots bound anywhere inside the target subtree.
    inner: FxHashSet<Count>,
    /// Flat `(owner_slot, edge_idx)` pairs sorted by `owner_slot` after BFS expansion.
    owner_edges: Vec<(Count, usize)>,
}

impl<'a> CacheGraph<'a> {
    /// Flattens `target` into a BFS arena and sorts `(owner, edge_idx)` waiter records.
    fn from_root(target: &'a CompiledShape) -> Self {
        let mut graph = Self {
            nodes: Vec::with_capacity(8),
            edges: Vec::with_capacity(8),
            inner: FxHashSet::default(),
            owner_edges: Vec::with_capacity(4),
        };
        let root_slot = direct_bound_slot(target);
        if let Some(slot) = root_slot {
            graph.inner.extend([slot]);
        }
        graph.nodes.push(CacheNode {
            shape: target,
            bound_slot: root_slot,
            under_bounded: Flag::Lowered,
            edge_start: 0,
            edge_end: 0,
            binds_sibling_pos: Flag::Lowered,
        });
        let mut cursor = 0_usize;
        while cursor < graph.nodes.len() {
            graph.expand_node(cursor);
            cursor += 1;
        }
        graph.owner_edges.sort_unstable_by_key(|&(owner, _)| owner);
        graph
    }

    /// Expands outgoing edges of `nodes[cursor]` into `self.nodes`, `self.edges`, and `self.owner_edges`.
    fn expand_node(&mut self, cursor: usize) {
        let Some(parent) = self.nodes.get(cursor) else {
            return;
        };
        let shape = parent.shape;
        let parent_bounded = parent.under_bounded;
        let edge_start = self.edges.len();
        let base_child = self.nodes.len();
        self.nodes.reserve(shape.edges.len());
        self.edges.reserve(shape.edges.len());
        for (offset, edge) in shape.edges.iter().enumerate() {
            let target_node = base_child + offset;
            let is_probe_cardinality = if matches!(edge.seal, Seal::Absent)
                || (matches!(edge.seal, Seal::Count(_) | Seal::MoreThan(_))
                    && edge.target.has_captures == Flag::Lowered)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let child_bounded = if parent_bounded == Flag::Raised
                || (is_probe_cardinality == Flag::Lowered && edge.seal != Seal::Exists)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let bound_slot = direct_bound_slot(&edge.target);
            if let Some(slot) = bound_slot {
                self.inner.extend([slot]);
            }
            let owner_slot = match edge.key {
                EdgeKey::Equal { owner, .. } => {
                    self.owner_edges.push((owner, self.edges.len()));
                    Some(owner)
                }
                EdgeKey::Unkeyed => None,
            };
            self.edges.push(CacheEdge {
                parent_node: cursor,
                target_node,
                binds_pos: classify::bind_seal(edge.seal),
                is_probe_cardinality,
                owner_slot,
            });
            self.nodes.push(CacheNode {
                shape: &edge.target,
                bound_slot,
                under_bounded: child_bounded,
                edge_start: 0,
                edge_end: 0,
                binds_sibling_pos: Flag::Lowered,
            });
        }
        let edge_end = self.edges.len();
        if let Some(node) = self.nodes.get_mut(cursor) {
            node.edge_start = edge_start;
            node.edge_end = edge_end;
        }
    }

    /// Propagates bottom-up positive `sibling` slot bindings across all nodes.
    fn propagate_sibling_binding(&mut self, sibling: Count) {
        for node in &mut self.nodes {
            if node.bound_slot == Some(sibling) {
                node.binds_sibling_pos = Flag::Raised;
            }
        }
        for edge in self.edges.iter().rev() {
            if edge.binds_pos == Flag::Raised
                && self
                    .nodes
                    .get(edge.target_node)
                    .is_some_and(|child| child.binds_sibling_pos == Flag::Raised)
                && let Some(parent) = self.nodes.get_mut(edge.parent_node)
            {
                parent.binds_sibling_pos = Flag::Raised;
            }
        }
    }

    /// Computes the monotone fixed-point closure of skipped nodes and skipped producer slots.
    fn compute_skipped_closure(&self) -> SkipClosure {
        let mut skipped_nodes = vec![Flag::Lowered; self.nodes.len()];
        let mut skipped_slots: FxHashSet<Count> = FxHashSet::default();
        let mut skip_queue: Vec<usize> = Vec::with_capacity(self.nodes.len());
        for edge in &self.edges {
            if self
                .nodes
                .get(edge.parent_node)
                .is_some_and(|parent| parent.under_bounded == Flag::Lowered)
                && (edge.is_probe_cardinality == Flag::Raised
                    || edge
                        .owner_slot
                        .is_some_and(|owner| !self.inner.contains(&owner)))
            {
                skip_queue.push(edge.target_node);
            }
        }
        while let Some(node_idx) = skip_queue.pop() {
            if skipped_nodes.get(node_idx).copied() == Some(Flag::Raised) {
                continue;
            }
            if let Some(flag) = skipped_nodes.get_mut(node_idx) {
                *flag = Flag::Raised;
            }
            let Some(node) = self.nodes.get(node_idx) else {
                continue;
            };
            if let Some(slot) = node.bound_slot
                && skipped_slots.insert(slot)
            {
                let start = self.owner_edges.partition_point(|&(owner, _)| owner < slot);
                let end = self
                    .owner_edges
                    .partition_point(|&(owner, _)| owner <= slot);
                if let Some(waiters) = self.owner_edges.get(start..end) {
                    skip_queue.extend(waiters.iter().filter_map(|&(_, edge_idx)| {
                        let edge_rec = self.edges.get(edge_idx)?;
                        let parent = self.nodes.get(edge_rec.parent_node)?;
                        (parent.under_bounded == Flag::Lowered).then_some(edge_rec.target_node)
                    }));
                }
            }
            if let Some(child_edges) = self.edges.get(node.edge_start..node.edge_end) {
                skip_queue.extend(child_edges.iter().map(|edge_rec| edge_rec.target_node));
            }
        }
        SkipClosure {
            nodes: skipped_nodes,
            slots: skipped_slots,
        }
    }

    /// Reports whether any active or frontier-skipped edge or bounded join violates cacheability.
    fn is_cacheable_under(&self, skipped: &SkipClosure) -> Flag {
        for edge in &self.edges {
            if skipped.nodes.get(edge.parent_node).copied() == Some(Flag::Raised) {
                continue;
            }
            let target_binds_sibling = self
                .nodes
                .get(edge.target_node)
                .is_some_and(|child| child.binds_sibling_pos == Flag::Raised);
            if skipped.nodes.get(edge.target_node).copied() == Some(Flag::Raised) {
                if target_binds_sibling {
                    return Flag::Lowered;
                }
                continue;
            }
            let parent_bounded = self
                .nodes
                .get(edge.parent_node)
                .is_some_and(|parent| parent.under_bounded == Flag::Raised);
            if edge.is_probe_cardinality == Flag::Raised && target_binds_sibling {
                return Flag::Lowered;
            }
            if parent_bounded
                && edge.owner_slot.is_some_and(|owner| {
                    !self.inner.contains(&owner) || skipped.slots.contains(&owner)
                })
            {
                return Flag::Lowered;
            }
        }
        let has_uncacheable_join = self
            .nodes
            .iter()
            .enumerate()
            .filter(|&(idx, node)| {
                skipped.nodes.get(idx).copied() != Some(Flag::Raised)
                    && node.under_bounded == Flag::Raised
            })
            .flat_map(|(_, node)| node.shape.join_tests.iter())
            .any(|join_test| {
                matches!(
                    join_test.other,
                    JoinTarget::Slot(slot)
                        if !self.inner.contains(&slot) || skipped.slots.contains(&slot)
                )
            });
        if has_uncacheable_join {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }
}

/// Reports whether a keyed sibling/child/descendant edge target is safe to cache across distinct owners.
///
/// Outer-slot joins on `target` itself (such as `d.start > a.start`) and along `Seal::Exists` paths,
/// non-binding cardinality probes, and outer-keyed edges not binding `sibling` are skipped during
/// `CollectKeys` and enforced verbatim at probe time, so they preserve O(1) index cacheability.
/// Computes the exact skipped-producer fixed point in O(V + E) time over a flattened tree arena.
pub(super) fn edge_target_is_cacheable(target: &CompiledShape, sibling: Count) -> Flag {
    let mut graph = CacheGraph::from_root(target);
    graph.propagate_sibling_binding(sibling);
    let skipped = graph.compute_skipped_closure();
    graph.is_cacheable_under(&skipped)
}

/// Whether a dynamic text needle scan item sits on the target root or a nested descendant.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NeedleOrigin {
    /// Directly on the target root shape itself.
    Root,
    /// Inside a strict descendant of the target root.
    Nested,
}

/// Worklist item for iterative dynamic text-needle slot discovery.
enum NeedleScanItem<'a> {
    /// Inspect join tests and descendant edges on this shape.
    Shape(&'a CompiledShape, NeedleOrigin),
    /// Inspect a single join test for an exact outer-slot text equality.
    Join(&'a CompiledJoinTest, NeedleOrigin),
}

/// Find an outer slot whose exact `.text` bytes are required on `root` or inside its subtree via `Equal` join.
pub(super) fn find_dyn_text_needle(root: &CompiledShape) -> DynNeedleTarget {
    let mut stack = vec![NeedleScanItem::Shape(root, NeedleOrigin::Root)];
    while let Some(item) = stack.pop() {
        match item {
            NeedleScanItem::Shape(shape, origin) => {
                stack.extend(
                    shape
                        .edges
                        .iter()
                        .rev()
                        .filter(|edge| {
                            matches!(
                                edge.navigation,
                                Navigation::Field(_) | Navigation::Child | Navigation::Descendant
                            ) && !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
                        })
                        .map(|edge| NeedleScanItem::Shape(&edge.target, NeedleOrigin::Nested)),
                );
                stack.extend(
                    shape
                        .join_tests
                        .iter()
                        .rev()
                        .map(|jt| NeedleScanItem::Join(jt, origin)),
                );
            }
            NeedleScanItem::Join(jt, origin) => {
                if jt.operator == Comparison::Equal
                    && jt.self_prop == MatchProperty::Text
                    && jt.other_prop == MatchProperty::Text
                    && matches!(jt.self_affix, JoinAffix::None)
                    && matches!(jt.other_affix, JoinAffix::None)
                    && let JoinTarget::Slot(slot) = jt.other
                {
                    return match origin {
                        NeedleOrigin::Root => DynNeedleTarget::Root(slot),
                        NeedleOrigin::Nested => DynNeedleTarget::Nested(slot),
                    };
                }
            }
        }
    }
    DynNeedleTarget::Absent
}

/// Merge two `DescAncDepth` requirements, taking the maximum depth needed.
const fn max_anc_depth(lhs: DescAncDepth, rhs: DescAncDepth) -> DescAncDepth {
    match (lhs, rhs) {
        (DescAncDepth::Full, _) | (_, DescAncDepth::Full) => DescAncDepth::Full,
        (DescAncDepth::Bounded(left_depth), DescAncDepth::Bounded(right_depth)) => {
            DescAncDepth::Bounded(if left_depth >= right_depth {
                left_depth
            } else {
                right_depth
            })
        }
        (DescAncDepth::Bounded(depth), DescAncDepth::None)
        | (DescAncDepth::None, DescAncDepth::Bounded(depth)) => DescAncDepth::Bounded(depth),
        (DescAncDepth::None, DescAncDepth::None) => DescAncDepth::None,
    }
}

/// Stateful scanner computing the maximum ancestor-chain depth required for a descendant target.
struct DescAncScanner<'a> {
    /// Highest ancestor depth required so far.
    need: DescAncDepth,
    /// Worklist of `(shape, upward_steps, downward_steps)` tuples.
    stack: Vec<(&'a CompiledShape, u16, u16)>,
}

impl<'a> DescAncScanner<'a> {
    /// Inspect one shape's outgoing edges to update required ancestor depth and enqueue children.
    fn push_edges(
        &mut self,
        edges: &'a [CompiledEdge],
        upward_steps: u16,
        downward_steps: u16,
    ) -> DescAncDepth {
        for edge in edges {
            match edge.navigation {
                Navigation::Nearest
                | Navigation::Ancestor
                | Navigation::Declaration
                | Navigation::Shadowed => return DescAncDepth::Full,
                Navigation::Parent => {
                    let next_up = upward_steps.saturating_add(1);
                    let depth_from_root = next_up.saturating_sub(downward_steps);
                    if depth_from_root > 0 {
                        self.need =
                            max_anc_depth(self.need, DescAncDepth::Bounded(depth_from_root));
                    }
                    self.stack.push((&edge.target, next_up, downward_steps));
                }
                Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading => {
                    let depth_from_root = upward_steps
                        .saturating_add(1)
                        .saturating_sub(downward_steps);
                    if depth_from_root > 0 {
                        self.need =
                            max_anc_depth(self.need, DescAncDepth::Bounded(depth_from_root));
                    }
                    self.stack
                        .push((&edge.target, upward_steps, downward_steps));
                }
                Navigation::Descendant if edge.key != EdgeKey::Unkeyed => {
                    return DescAncDepth::Full;
                }
                Navigation::Field(_) | Navigation::Child | Navigation::Descendant => {
                    self.stack
                        .push((&edge.target, upward_steps, downward_steps.saturating_add(1)));
                }
            }
        }
        self.need
    }
}

/// Compute the exact ancestor-chain depth required in `extra_ancestors` for a keyed descendant target.
///
/// `ancestor_count` queries are served in O(1) from precomputed `cand_anc_counts`, so a target using
/// only `parent` + `ancestor_count` needs `Bounded(1)` instead of reconstructing the full O(D) chain.
pub(super) fn desc_anc_depth(root: &CompiledShape) -> DescAncDepth {
    let mut scanner = DescAncScanner {
        need: DescAncDepth::None,
        stack: vec![(root, 0_u16, 0_u16)],
    };
    while let Some((shape, upward_steps, downward_steps)) = scanner.stack.pop() {
        let local_one = shape.uses_index == Flag::Raised || shape.element != MatchElement::Node;
        if local_one {
            let depth_from_root = upward_steps
                .saturating_add(1)
                .saturating_sub(downward_steps);
            if depth_from_root > 0 {
                scanner.need = max_anc_depth(scanner.need, DescAncDepth::Bounded(depth_from_root));
            }
        }
        if scanner.push_edges(&shape.edges, upward_steps, downward_steps) == DescAncDepth::Full {
            return DescAncDepth::Full;
        }
    }
    scanner.need
}

/// Extract compile-time span-order lower and upper bounds from `target.join_tests` for `desc_dfs` pruning.
pub(super) fn find_desc_bounds(target: &CompiledShape) -> (DescLowerBound, DescUpperBound) {
    let mut min_bound = DescLowerBound::Unbounded;
    let mut max_bound = DescUpperBound::Unbounded;
    for jt in &target.join_tests {
        if !matches!(jt.self_affix, JoinAffix::None) || !matches!(jt.other_affix, JoinAffix::None) {
            continue;
        }
        let JoinTarget::Slot(slot) = jt.other else {
            continue;
        };
        match (jt.self_prop, jt.operator, jt.other_prop) {
            (MatchProperty::Start, Comparison::Greater, MatchProperty::Start) => {
                if min_bound == DescLowerBound::Unbounded {
                    min_bound = DescLowerBound::AfterStart(slot);
                }
            }
            (MatchProperty::Start, Comparison::AtLeast, MatchProperty::Start) => {
                if min_bound == DescLowerBound::Unbounded {
                    min_bound = DescLowerBound::AtLeastStart(slot);
                }
            }
            (
                MatchProperty::Start,
                Comparison::AtLeast | Comparison::Greater,
                MatchProperty::End,
            ) => {
                min_bound = DescLowerBound::AtLeastEnd(slot);
            }
            (MatchProperty::Start | MatchProperty::End, Comparison::Less, MatchProperty::Start) => {
                if max_bound == DescUpperBound::Unbounded {
                    max_bound = DescUpperBound::BeforeStart(slot);
                }
            }
            (
                MatchProperty::Start | MatchProperty::End,
                Comparison::AtMost,
                MatchProperty::Start,
            ) => {
                if max_bound == DescUpperBound::Unbounded {
                    max_bound = DescUpperBound::AtMostStart(slot);
                }
            }
            (MatchProperty::Start, Comparison::Less, MatchProperty::End)
                if max_bound == DescUpperBound::Unbounded =>
            {
                max_bound = DescUpperBound::BeforeEnd(slot);
            }
            _ => {}
        }
    }
    (min_bound, max_bound)
}

/// Reports whether a shape or any nested edge navigates upward or across siblings.
pub(super) fn shape_needs_anc(shape: &CompiledShape) -> Flag {
    classify::shape_needs_ancestors(shape)
}

/// Order local fact tests so cheap pure-AST facts run before semantic/CFG/regex facts.
pub(super) const fn fact_cost_rank(prop: SyntaxProperty) -> FactRank {
    FactRank(match prop {
        SyntaxProperty::StaticName
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => 0,
        SyntaxProperty::ExpressionPure | SyntaxProperty::ExpressionKey => 1,
        SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId => 2,
        SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => 3,
    })
}
