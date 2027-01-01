//! Static VM lowering analysis: execution strategy, token scope, dynamic needles, and fact cost ranks.

use super::classify;
use crate::direct_match::concepts::compiler_shape::types::ExportCaps;
use crate::direct_match::concepts::compiler_vm::schema::{
    CacheEdge, CacheGraph, CacheNode, DescAncFrame, DescAncScanner, IndexedFactTest,
    NeedleScanItem, OwnerEdgeWaiter, SkipClosure, VmBuilder, VmDescBounds,
};
use crate::direct_match::concepts::compiler_vm::types::{
    AncStepCount, AxisBoundU32, FactRank, GraphEdgeIdx, GraphNodeIdx, NeedleOrigin, SlotLookup,
    TokenScopeNeed, VmReg, VmRootStep,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, AxisExec, CompiledRegex, DescAncDepth, DynNeedleTarget, JoinAffix, JoinTarget,
    LineExact, OpSpellingFilter,
};
use crate::direct_match::concepts::vm_ops::schema::{
    DescLowerBound, DescUpperBound, OpCheckData, RegexCheckData, SourceCheckData, VmOp,
};
use crate::direct_match::errors::DirectCompileError;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchElement, MatchProperty, Navigation, Seal,
};
use std::mem;

/// Convert a `Count` cardinality bound to `AxisBoundU32`, failing loudly on overflow.
fn count_to_axis_bound(count: Count) -> Result<AxisBoundU32, DirectCompileError> {
    match u32::try_from(count.0) {
        Ok(val) => Ok(AxisBoundU32(val)),
        Err(..) => Err(DirectCompileError::InvalidCapture),
    }
}

/// Resolves the VM axis execution mode from a seal and capture-export capability.
pub(super) fn resolve_axis_exec(
    seal: Seal,
    export: ExportCaps,
) -> Result<AxisExec, DirectCompileError> {
    Ok(match (seal, export) {
        (Seal::Absent | Seal::Count(Count(0)), _) => AxisExec::ProbeAbsent,
        (Seal::Exists | Seal::First | Seal::Last, ExportCaps::Probe) => AxisExec::ProbeExists,
        (Seal::Count(count), ExportCaps::Probe) => {
            AxisExec::ProbeCount(count_to_axis_bound(count)?.0)
        }
        (Seal::MoreThan(count), ExportCaps::Probe) => {
            AxisExec::ProbeMoreThan(count_to_axis_bound(count)?.0)
        }
        (Seal::Exists, ExportCaps::Export) => AxisExec::StreamExists,
        (Seal::First, ExportCaps::Export) => AxisExec::StreamFirst,
        (Seal::Last, ExportCaps::Export) => AxisExec::CollectLast,
        (Seal::Count(count), ExportCaps::Export) => {
            AxisExec::CollectCount(count_to_axis_bound(count)?.0)
        }
        (Seal::MoreThan(count), ExportCaps::Export) => {
            AxisExec::CollectMoreThan(count_to_axis_bound(count)?.0)
        }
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

/// Returns the direct capture slot bound on `shape`, if any.
const fn direct_bound_slot(shape: &CompiledShape) -> SlotLookup {
    match shape.capture {
        CaptureMode::Project => SlotLookup::Found(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => SlotLookup::Found(slot),
        CaptureMode::Local => SlotLookup::Absent,
    }
}

/// Expands outgoing edges of `graph.nodes[cursor]` into `graph.nodes`, `graph.edges`, and `graph.owner_edges`.
pub(super) fn expand_cache_node(graph: &mut CacheGraph<'_>, cursor: GraphNodeIdx) {
    let Some(parent) = graph.nodes.get(cursor.0) else {
        return;
    };
    let shape = parent.shape;
    let parent_bounded = parent.under_bounded;
    let edge_start = GraphEdgeIdx(graph.edges.len());
    let base_child = graph.nodes.len();
    graph.nodes.reserve(shape.edges.len());
    graph.edges.reserve(shape.edges.len());
    for (offset, edge) in shape.edges.iter().enumerate() {
        let target_node = GraphNodeIdx(base_child + offset);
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
        if let SlotLookup::Found(slot) = bound_slot {
            graph.inner.extend([slot]);
        }
        let owner_slot = match edge.key {
            EdgeKey::Equal { owner, .. } => {
                graph.owner_edges.push(OwnerEdgeWaiter {
                    owner,
                    edge_idx: GraphEdgeIdx(graph.edges.len()),
                });
                SlotLookup::Found(owner)
            }
            EdgeKey::Unkeyed => SlotLookup::Absent,
        };
        graph.edges.push(CacheEdge {
            parent_node: cursor,
            target_node,
            binds_pos: classify::bind_seal(edge.seal),
            is_probe_cardinality,
            owner_slot,
        });
        graph.nodes.push(CacheNode {
            shape: &edge.target,
            bound_slot,
            under_bounded: child_bounded,
            edge_start: GraphEdgeIdx(0),
            edge_end: GraphEdgeIdx(0),
            binds_sibling_pos: Flag::Lowered,
        });
    }
    let edge_end = GraphEdgeIdx(graph.edges.len());
    if let Some(node) = graph.nodes.get_mut(cursor.0) {
        node.edge_start = edge_start;
        node.edge_end = edge_end;
    }
}

/// Flattens `target` into a BFS `CacheGraph` arena and sorts owner waiter records.
fn build_cache_graph(target: &CompiledShape) -> CacheGraph<'_> {
    let mut graph = CacheGraph {
        nodes: Vec::with_capacity(8),
        edges: Vec::with_capacity(8),
        inner: FxHashSet::with_hasher(FxBuildHasher),
        owner_edges: Vec::with_capacity(4),
    };
    let root_slot = direct_bound_slot(target);
    if let SlotLookup::Found(slot) = root_slot {
        graph.inner.extend([slot]);
    }
    graph.nodes.push(CacheNode {
        shape: target,
        bound_slot: root_slot,
        under_bounded: Flag::Lowered,
        edge_start: GraphEdgeIdx(0),
        edge_end: GraphEdgeIdx(0),
        binds_sibling_pos: Flag::Lowered,
    });
    let mut cursor = 0_usize;
    while cursor < graph.nodes.len() {
        expand_cache_node(&mut graph, GraphNodeIdx(cursor));
        cursor += 1;
    }
    graph
        .owner_edges
        .sort_unstable_by_key(|waiter| waiter.owner);
    graph
}

/// Propagates bottom-up positive `sibling` slot bindings across all nodes in `graph`.
pub(super) fn propagate_sibling_binding(graph: &mut CacheGraph<'_>, sibling: Count) {
    for node in &mut graph.nodes {
        if node.bound_slot == SlotLookup::Found(sibling) {
            node.binds_sibling_pos = Flag::Raised;
        }
    }
    for edge in graph.edges.iter().rev() {
        if edge.binds_pos == Flag::Raised
            && graph
                .nodes
                .get(edge.target_node.0)
                .is_some_and(|child| child.binds_sibling_pos == Flag::Raised)
            && let Some(parent) = graph.nodes.get_mut(edge.parent_node.0)
        {
            parent.binds_sibling_pos = Flag::Raised;
        }
    }
}

/// Computes the monotone fixed-point closure of skipped nodes and skipped producer slots.
fn compute_skipped_closure(graph: &CacheGraph<'_>) -> SkipClosure {
    let mut skipped_nodes = vec![Flag::Lowered; graph.nodes.len()];
    let mut skipped_slots: FxHashSet<Count> = FxHashSet::with_hasher(FxBuildHasher);
    let mut skip_queue: Vec<GraphNodeIdx> = graph
        .edges
        .iter()
        .filter(|edge| {
            graph
                .nodes
                .get(edge.parent_node.0)
                .is_some_and(|parent| parent.under_bounded == Flag::Lowered)
                && (edge.is_probe_cardinality == Flag::Raised
                    || matches!(
                        edge.owner_slot,
                        SlotLookup::Found(owner) if !graph.inner.contains(&owner)
                    ))
        })
        .map(|edge| edge.target_node)
        .collect();
    while let Some(node_idx) = skip_queue.pop() {
        if skipped_nodes.get(node_idx.0).copied() == Some(Flag::Raised) {
            continue;
        }
        if let Some(flag) = skipped_nodes.get_mut(node_idx.0) {
            *flag = Flag::Raised;
        }
        let Some(node) = graph.nodes.get(node_idx.0) else {
            continue;
        };
        if let SlotLookup::Found(slot) = node.bound_slot
            && skipped_slots.insert(slot)
        {
            let start = graph
                .owner_edges
                .partition_point(|waiter| waiter.owner < slot);
            let end = graph
                .owner_edges
                .partition_point(|waiter| waiter.owner <= slot);
            if let Some(waiters) = graph.owner_edges.get(start..end) {
                skip_queue.extend(waiters.iter().filter_map(|waiter| {
                    let edge_rec = graph.edges.get(waiter.edge_idx.0)?;
                    let parent = graph.nodes.get(edge_rec.parent_node.0)?;
                    (parent.under_bounded == Flag::Lowered).then_some(edge_rec.target_node)
                }));
            }
        }
        if let Some(child_edges) = graph.edges.get(node.edge_start.0..node.edge_end.0) {
            skip_queue.extend(child_edges.iter().map(|edge_rec| edge_rec.target_node));
        }
    }
    SkipClosure {
        nodes: skipped_nodes,
        slots: skipped_slots,
    }
}

/// Reports whether any active or frontier-skipped edge or bounded join violates cacheability.
fn is_cacheable_under(graph: &CacheGraph<'_>, skipped: &SkipClosure) -> Flag {
    for edge in &graph.edges {
        if skipped.nodes.get(edge.parent_node.0).copied() == Some(Flag::Raised) {
            continue;
        }
        let target_binds_sibling = graph
            .nodes
            .get(edge.target_node.0)
            .is_some_and(|child| child.binds_sibling_pos == Flag::Raised);
        if skipped.nodes.get(edge.target_node.0).copied() == Some(Flag::Raised) {
            if target_binds_sibling {
                return Flag::Lowered;
            }
            continue;
        }
        let parent_bounded = graph
            .nodes
            .get(edge.parent_node.0)
            .is_some_and(|parent| parent.under_bounded == Flag::Raised);
        if edge.is_probe_cardinality == Flag::Raised && target_binds_sibling {
            return Flag::Lowered;
        }
        if parent_bounded
            && matches!(
                edge.owner_slot,
                SlotLookup::Found(owner)
                    if !graph.inner.contains(&owner) || skipped.slots.contains(&owner)
            )
        {
            return Flag::Lowered;
        }
    }
    let has_uncacheable_join = graph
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
                    if !graph.inner.contains(&slot) || skipped.slots.contains(&slot)
            )
        });
    if has_uncacheable_join {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Reports whether a keyed sibling/child/descendant edge target is safe to cache across distinct owners.
///
/// Outer-slot joins on `target` itself (such as `d.start > a.start`) and along `Seal::Exists` paths,
/// non-binding cardinality probes, and outer-keyed edges not binding `sibling` are skipped during
/// `CollectKeys` and enforced verbatim at probe time, so they preserve O(1) index cacheability.
/// Computes the exact skipped-producer fixed point in O(V + E) time over a flattened tree arena.
pub(super) fn edge_target_is_cacheable(target: &CompiledShape, sibling: Count) -> Flag {
    let mut graph = build_cache_graph(target);
    propagate_sibling_binding(&mut graph, sibling);
    let skipped = compute_skipped_closure(&graph);
    is_cacheable_under(&graph, &skipped)
}

/// Find an outer slot whose exact `.text` bytes are required on `root` or inside its subtree via `Equal` join.
pub(super) fn find_dyn_text_needle(root: &CompiledShape) -> DynNeedleTarget {
    let mut stack = vec![NeedleScanItem::Shape {
        shape: root,
        origin: NeedleOrigin::Root,
    }];
    while let Some(item) = stack.pop() {
        match item {
            NeedleScanItem::Shape { shape, origin } => {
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
                        .map(|edge| NeedleScanItem::Shape {
                            shape: &edge.target,
                            origin: NeedleOrigin::Nested,
                        }),
                );
                stack.extend(
                    shape
                        .join_tests
                        .iter()
                        .rev()
                        .map(|join| NeedleScanItem::Join { join, origin }),
                );
            }
            NeedleScanItem::Join { join, origin } => {
                if join.operator == Comparison::Equal
                    && join.self_prop == MatchProperty::Text
                    && join.other_prop == MatchProperty::Text
                    && matches!(join.self_affix, JoinAffix::None)
                    && matches!(join.other_affix, JoinAffix::None)
                    && let JoinTarget::Slot(slot) = join.other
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

/// Inspect one shape's outgoing edges to update required ancestor depth and enqueue children.
pub(super) fn push_desc_anc_edges<'a>(
    scanner: &mut DescAncScanner<'a>,
    edges: &'a [CompiledEdge],
    upward_steps: AncStepCount,
    downward_steps: AncStepCount,
) -> DescAncDepth {
    for edge in edges {
        match edge.navigation {
            Navigation::Nearest
            | Navigation::Ancestor
            | Navigation::Declaration
            | Navigation::Shadowed => return DescAncDepth::Full,
            Navigation::Parent => {
                let next_up = upward_steps.0.saturating_add(1);
                let depth_from_root = next_up.saturating_sub(downward_steps.0);
                if depth_from_root > 0 {
                    scanner.need =
                        max_anc_depth(scanner.need, DescAncDepth::Bounded(depth_from_root));
                }
                scanner.stack.push(DescAncFrame {
                    shape: &edge.target,
                    upward_steps: AncStepCount(next_up),
                    downward_steps,
                });
            }
            Navigation::After
            | Navigation::Before
            | Navigation::Prev
            | Navigation::Prior
            | Navigation::Next
            | Navigation::Leading => {
                let depth_from_root = upward_steps
                    .0
                    .saturating_add(1)
                    .saturating_sub(downward_steps.0);
                if depth_from_root > 0 {
                    scanner.need =
                        max_anc_depth(scanner.need, DescAncDepth::Bounded(depth_from_root));
                }
                scanner.stack.push(DescAncFrame {
                    shape: &edge.target,
                    upward_steps,
                    downward_steps,
                });
            }
            Navigation::Descendant if edge.key != EdgeKey::Unkeyed => {
                return DescAncDepth::Full;
            }
            Navigation::Field(_) | Navigation::Child | Navigation::Descendant => {
                scanner.stack.push(DescAncFrame {
                    shape: &edge.target,
                    upward_steps,
                    downward_steps: AncStepCount(downward_steps.0.saturating_add(1)),
                });
            }
        }
    }
    scanner.need
}

/// Compute the exact ancestor-chain depth required in `extra_ancestors` for a keyed descendant target.
///
/// `ancestor_count` queries are served in O(1) from precomputed `cand_anc_counts`, so a target using
/// only `parent` + `ancestor_count` needs `Bounded(1)` instead of reconstructing the full O(D) chain.
pub(super) fn desc_anc_depth(root: &CompiledShape) -> DescAncDepth {
    let mut scanner = DescAncScanner {
        need: DescAncDepth::None,
        stack: vec![DescAncFrame {
            shape: root,
            upward_steps: AncStepCount(0),
            downward_steps: AncStepCount(0),
        }],
    };
    while let Some(frame) = scanner.stack.pop() {
        let local_one =
            frame.shape.uses_index == Flag::Raised || frame.shape.element != MatchElement::Node;
        if local_one {
            let depth_from_root = frame
                .upward_steps
                .0
                .saturating_add(1)
                .saturating_sub(frame.downward_steps.0);
            if depth_from_root > 0 {
                scanner.need = max_anc_depth(scanner.need, DescAncDepth::Bounded(depth_from_root));
            }
        }
        if push_desc_anc_edges(
            &mut scanner,
            &frame.shape.edges,
            frame.upward_steps,
            frame.downward_steps,
        ) == DescAncDepth::Full
        {
            return DescAncDepth::Full;
        }
    }
    scanner.need
}

/// Extract compile-time span-order lower and upper bounds from `target.join_tests` for `desc_dfs` pruning.
pub(super) fn find_desc_bounds(target: &CompiledShape) -> VmDescBounds {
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
    VmDescBounds {
        min_bound,
        max_bound,
    }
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

/// Emits local field-index, tag, operator, source, and line checks for `shape`, returning `shape`.
pub(super) fn emit_local_checks(
    builder: &mut VmBuilder,
    mut shape: CompiledShape,
    reg: VmReg,
) -> CompiledShape {
    let reg_u8 = reg.0;
    for &test in &shape.field_index_tests {
        builder
            .ops
            .push(VmOp::CheckFieldIndex { reg: reg_u8, test });
    }
    if !shape.tags.is_empty() {
        builder.ops.push(VmOp::CheckTag {
            reg: reg_u8,
            tags: mem::take(&mut shape.tags),
        });
    }
    let op_allow = mem::replace(&mut shape.op_spellings, OpSpellingFilter::Any);
    if !matches!(op_allow, OpSpellingFilter::Any) || !shape.exclude_op_spellings.is_empty() {
        builder.ops.push(VmOp::CheckOp {
            reg: reg_u8,
            data: Box::new(OpCheckData {
                allow: op_allow,
                exclude: mem::take(&mut shape.exclude_op_spellings),
            }),
        });
    }
    let src_allow = mem::take(&mut shape.source_one_of);
    if !src_allow.is_empty() || !shape.exclude_source_one_of.is_empty() {
        builder.ops.push(VmOp::CheckSource {
            reg: reg_u8,
            data: Box::new(SourceCheckData {
                allow: src_allow,
                exclude: mem::take(&mut shape.exclude_source_one_of),
            }),
        });
    }
    if shape.line_head == Flag::Raised || !matches!(shape.line_exact, LineExact::Any) {
        builder.ops.push(VmOp::CheckLine {
            reg: reg_u8,
            line_head: if shape.line_head == Flag::Raised {
                AncScope::Track
            } else {
                AncScope::None
            },
            exact: shape.line_exact,
        });
    }
    shape
}

/// Emits prefix fast-path checks and remaining regex checks for `shape`, returning `shape`.
pub(super) fn emit_regex_checks(
    builder: &mut VmBuilder,
    mut shape: CompiledShape,
    reg: VmReg,
    step: VmRootStep,
) -> CompiledShape {
    let reg_u8 = reg.0;
    let raw_matches = mem::take(&mut shape.matches);
    let mut rem_matches = Vec::with_capacity(raw_matches.len());
    for re in raw_matches {
        if let CompiledRegex::StartsWith(prefix) = re {
            builder.ops.push(VmOp::CheckPrefix {
                reg: reg_u8,
                prefix,
            });
        } else {
            rem_matches.push(re);
        }
    }
    let raw_excludes = mem::take(&mut shape.excludes);
    let mut rem_excludes = Vec::with_capacity(raw_excludes.len());
    for re in raw_excludes {
        if let CompiledRegex::StartsWith(prefix) = re {
            builder.ops.push(VmOp::ExcludePrefix {
                reg: reg_u8,
                prefix,
            });
        } else {
            rem_excludes.push(re);
        }
    }
    if !rem_matches.is_empty() || !rem_excludes.is_empty() {
        let needles = if step == VmRootStep::Nested {
            mem::take(&mut shape.required_needles)
        } else {
            shape.required_needles.iter().cloned().collect()
        };
        builder.ops.push(VmOp::CheckRegex {
            reg: reg_u8,
            data: Box::new(RegexCheckData {
                needles,
                matches: rem_matches.into_boxed_slice(),
                excludes: rem_excludes.into_boxed_slice(),
            }),
        });
    }
    shape
}

/// Emits cost-ordered fact checks, fact-OR groups, and join checks for `shape`, returning `shape`.
pub(super) fn emit_fact_and_join_checks(
    builder: &mut VmBuilder,
    mut shape: CompiledShape,
    reg: VmReg,
) -> Result<CompiledShape, DirectCompileError> {
    let reg_u8 = reg.0;
    let raw_facts = mem::take(&mut shape.fact_tests);
    if raw_facts.len() <= 1 {
        for test in raw_facts {
            builder.ops.push(VmOp::CheckFact {
                reg: reg_u8,
                test: Box::new(test),
            });
        }
    } else {
        let mut pending_facts: Vec<IndexedFactTest> = raw_facts
            .into_iter()
            .enumerate()
            .map(|(orig_idx, test)| IndexedFactTest {
                orig_idx: Count(orig_idx),
                test,
            })
            .collect();
        pending_facts
            .sort_unstable_by_key(|item| (fact_cost_rank(item.test.property), item.orig_idx));
        for item in pending_facts {
            builder.ops.push(VmOp::CheckFact {
                reg: reg_u8,
                test: Box::new(item.test),
            });
        }
    }
    for group in mem::take(&mut shape.fact_or_tests) {
        builder.ops.push(VmOp::CheckFactOr {
            reg: reg_u8,
            tests: group,
        });
    }

    let base_idx = builder.joins.len();
    builder.joins.extend(mem::take(&mut shape.join_tests));
    for idx in base_idx..builder.joins.len() {
        let join_idx = match u16::try_from(idx) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::InvalidCapture),
        };
        builder.ops.push(VmOp::CheckJoin {
            self_reg: reg_u8,
            join_idx,
        });
    }
    Ok(shape)
}
