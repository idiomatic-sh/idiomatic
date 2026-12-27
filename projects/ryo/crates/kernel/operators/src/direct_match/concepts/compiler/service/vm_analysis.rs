//! Static VM lowering analysis classify: execution strategy, token scope, dynamic needles, and fact cost ranks.

use super::super::types::{ExportCaps, FactRank, TokenScopeNeed};
use super::classify;
use crate::direct_match::concepts::vm_ir::ops::{DescLowerBound, DescUpperBound};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CompiledJoinTest, DescAncDepth, DynNeedleTarget, JoinAffix, JoinTarget,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchElement, MatchProperty, Navigation, Seal,
};
use std::collections::BTreeSet;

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

/// Collect all capture slots bound anywhere inside `root` (including local bindings in `Absent` probes)
/// so outer-slot dependency checks distinguish inner vs outer slots cleanly.
fn collect_inner_bound_slots(root: &CompiledShape, out: &mut BTreeSet<Count>) {
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        match shape.capture {
            CaptureMode::Project => {
                out.extend([Count(0)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([slot]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(shape.edges.iter().map(|edge| &edge.target));
    }
}

/// Returns `Flag::Raised` if `root` positively binds `wanted` anywhere in its subtree.
fn shape_binds_slot(root: &CompiledShape, wanted: Count) -> Flag {
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        let here = match shape.capture {
            CaptureMode::Project => wanted == Count(0),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot == wanted,
            CaptureMode::Local => false,
        };
        if here {
            return Flag::Raised;
        }
        stack.extend(
            shape
                .edges
                .iter()
                .filter(|edge| classify::bind_seal(edge.seal) == Flag::Raised)
                .map(|edge| &edge.target),
        );
    }
    Flag::Lowered
}

/// Worklist item for checking nested outer-slot dependencies under bounded quantifiers.
enum CacheScanItem<'a> {
    /// Inspect edges and join tests on this shape with bounded-quantifier nesting flag.
    Shape(&'a CompiledShape, Flag),
    /// Inspect an outgoing edge and its target shape with parent bounded-quantifier nesting flag.
    Edge(&'a CompiledEdge, Flag),
    /// Inspect a single join test for outer-slot references under bounded quantifiers.
    Join(&'a CompiledJoinTest, Flag),
}

/// Outcome of one transitive skipped-producer scan pass over a `KeyedNested` target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CacheScanPass {
    /// No uncacheable dependency observed in this pass.
    Clean,
    /// Found an outer or transitively skipped dependency inside a bounded quantifier or on `sibling`.
    Uncacheable,
}

/// Run one pass of the transitive skipped-producer scan, collecting newly skipped slots into `skipped`.
fn scan_uncacheable_pass<'a>(
    root: &'a CompiledShape,
    inner: &BTreeSet<Count>,
    sibling: Count,
    skipped: &mut BTreeSet<Count>,
    stack: &mut Vec<CacheScanItem<'a>>,
) -> CacheScanPass {
    stack.clear();
    stack.push(CacheScanItem::Shape(root, Flag::Lowered));
    while let Some(item) = stack.pop() {
        match item {
            CacheScanItem::Shape(shape, under_bounded) => {
                stack.extend(
                    shape
                        .edges
                        .iter()
                        .map(|edge| CacheScanItem::Edge(edge, under_bounded)),
                );
                stack.extend(
                    shape
                        .join_tests
                        .iter()
                        .map(|jt| CacheScanItem::Join(jt, under_bounded)),
                );
            }
            CacheScanItem::Edge(edge, under_bounded) => {
                let is_probe_cardinality = matches!(edge.seal, Seal::Absent)
                    || (matches!(edge.seal, Seal::Count(_) | Seal::MoreThan(_))
                        && edge.target.has_captures == Flag::Lowered);
                let owner_unavail = match edge.key {
                    EdgeKey::Equal { owner, .. }
                        if !inner.contains(&owner) || skipped.contains(&owner) =>
                    {
                        Flag::Raised
                    }
                    EdgeKey::Unkeyed | EdgeKey::Equal { .. } => Flag::Lowered,
                };
                if is_probe_cardinality {
                    if shape_binds_slot(&edge.target, sibling) == Flag::Raised {
                        return CacheScanPass::Uncacheable;
                    }
                    if under_bounded == Flag::Raised {
                        if owner_unavail == Flag::Raised {
                            return CacheScanPass::Uncacheable;
                        }
                        stack.push(CacheScanItem::Shape(&edge.target, Flag::Raised));
                    } else {
                        collect_inner_bound_slots(&edge.target, skipped);
                    }
                    continue;
                }
                if owner_unavail == Flag::Raised {
                    if under_bounded == Flag::Raised
                        || shape_binds_slot(&edge.target, sibling) == Flag::Raised
                    {
                        return CacheScanPass::Uncacheable;
                    }
                    collect_inner_bound_slots(&edge.target, skipped);
                    continue;
                }
                let child_bounded = if under_bounded == Flag::Raised || edge.seal != Seal::Exists {
                    Flag::Raised
                } else {
                    Flag::Lowered
                };
                stack.push(CacheScanItem::Shape(&edge.target, child_bounded));
            }
            CacheScanItem::Join(join_test, under_bounded) => {
                if under_bounded == Flag::Raised
                    && let JoinTarget::Slot(slot) = join_test.other
                    && (!inner.contains(&slot) || skipped.contains(&slot))
                {
                    return CacheScanPass::Uncacheable;
                }
            }
        }
    }
    CacheScanPass::Clean
}

/// Reports whether `root` has any outer-slot or transitively skipped-producer dependency that
/// cannot be soundly skipped during `CollectKeys`.
///
/// Outside bounded quantifiers (`First`/`Last`/`CollectCount`/`CollectMoreThan`), outer-slot `CheckJoin`s,
/// non-binding cardinality probes (`ProbeAbsent`/`ProbeCount`/`ProbeMoreThan`), and outer-keyed edges that do
/// not bind `sibling` are skipped during `CollectKeys` to build an invariant superset index ONCE per owner.
/// Any slot bound inside a skipped edge is unavailable during `CollectKeys`; this fixed-point closure rejects
/// any bounded quantifier or `sibling`-binding edge that transitively depends on a skipped slot.
fn target_has_uncacheable_outer_dep(
    root: &CompiledShape,
    inner: &BTreeSet<Count>,
    sibling: Count,
) -> Flag {
    let mut skipped = BTreeSet::new();
    let mut stack = Vec::new();
    loop {
        let prev_skipped = skipped.len();
        if scan_uncacheable_pass(root, inner, sibling, &mut skipped, &mut stack)
            == CacheScanPass::Uncacheable
        {
            return Flag::Raised;
        }
        if skipped.len() == prev_skipped {
            return Flag::Lowered;
        }
    }
}

/// Reports whether a keyed sibling/child/descendant edge target is safe to cache across distinct owners.
///
/// Outer-slot joins on `target` itself (such as `d.start > a.start`) and along `Seal::Exists` paths,
/// non-binding cardinality probes, and outer-keyed edges not binding `sibling` are skipped during
/// `CollectKeys` and enforced verbatim at probe time, so they preserve O(1) index cacheability.
pub(super) fn edge_target_is_cacheable(target: &CompiledShape, sibling: Count) -> Flag {
    let mut inner = BTreeSet::new();
    collect_inner_bound_slots(target, &mut inner);
    if target_has_uncacheable_outer_dep(target, &inner, sibling) == Flag::Raised {
        Flag::Lowered
    } else {
        Flag::Raised
    }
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

/// Inspect one shape's outgoing edges to update required ancestor depth and enqueue children.
fn push_desc_anc_edges<'a>(
    edges: &'a [CompiledEdge],
    upward_steps: u16,
    downward_steps: u16,
    need: &mut DescAncDepth,
    stack: &mut Vec<(&'a CompiledShape, u16, u16)>,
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
                    *need = max_anc_depth(*need, DescAncDepth::Bounded(depth_from_root));
                }
                stack.push((&edge.target, next_up, downward_steps));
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
                    *need = max_anc_depth(*need, DescAncDepth::Bounded(depth_from_root));
                }
                stack.push((&edge.target, upward_steps, downward_steps));
            }
            Navigation::Field(_) | Navigation::Child | Navigation::Descendant => {
                stack.push((&edge.target, upward_steps, downward_steps.saturating_add(1)));
            }
        }
    }
    *need
}

/// Compute the exact ancestor-chain depth required in `extra_ancestors` for a keyed descendant target.
///
/// `ancestor_count` queries are served in O(1) from precomputed `cand_anc_counts`, so a target using
/// only `parent` + `ancestor_count` needs `Bounded(1)` instead of reconstructing the full O(D) chain.
pub(super) fn desc_anc_depth(root: &CompiledShape) -> DescAncDepth {
    let mut need = DescAncDepth::None;
    let mut stack: Vec<(&CompiledShape, u16, u16)> = vec![(root, 0_u16, 0_u16)];
    while let Some((shape, upward_steps, downward_steps)) = stack.pop() {
        let local_one = shape.uses_index == Flag::Raised || shape.element != MatchElement::Node;
        if local_one {
            let depth_from_root = upward_steps
                .saturating_add(1)
                .saturating_sub(downward_steps);
            if depth_from_root > 0 {
                need = max_anc_depth(need, DescAncDepth::Bounded(depth_from_root));
            }
        }
        if push_desc_anc_edges(
            &shape.edges,
            upward_steps,
            downward_steps,
            &mut need,
            &mut stack,
        ) == DescAncDepth::Full
        {
            return DescAncDepth::Full;
        }
    }
    need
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
