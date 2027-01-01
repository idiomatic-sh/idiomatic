//! Validation and Pass-1 post-folding capture collection for single-file `Selector` arenas.

use super::super::types::{
    AnchorKind, CompareArmEntry, FoldStage, NormalizedRootSelector, SelectFoldOutcome, SelfCapture,
};
use super::{canon_expr, fold, graph};
use crate::query_builder::types::{
    CaptureName, EmitBound, FileTest, SelectorLanguage, SetMembership, SuppressionPolicy,
    SuppressionScope,
};
use crate::query_builder::types::{
    ContextAxis, ContextPath, FactCondition, KindSelection, LexicalTest, NodeTest,
};
use crate::select::constants::{
    MAX_ARENA_NODES, MAX_STAGE2_EXCLUSION_PAIRS, ROOT_CAPTURE, ROOT_VAR_CAPTURE,
};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    Arm, BuilderFault, EmitTarget, EmitValue, NodeVar, Selector, Stage, StepKey, StepNode,
    VarBinding,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::table::types::Count;
use std::hash::Hash;
use std::mem;

/// Extract the capture name referenced by one `EmitBound`.
const fn bound_capture(bound: &EmitBound) -> &CaptureName {
    match bound {
        EmitBound::Start(cap)
        | EmitBound::End(cap)
        | EmitBound::LineStart(cap)
        | EmitBound::NextLine(cap) => cap,
    }
}

/// Classify whether `node` carries a regex `Capture` predicate intercepting `FactProperty::Text`.
fn node_capture_presence(node: &StepNode) -> SetMembership {
    if node
        .auto_tests
        .iter()
        .any(|test| matches!(test, NodeTest::Capture(_)))
        || node
            .file_tests
            .iter()
            .any(|test| matches!(test, FileTest::Capture(_)))
        || node
            .line_tests
            .iter()
            .any(|test| matches!(test, LexicalTest::Capture(_)))
    {
        SetMembership::In
    } else {
        SetMembership::NotIn
    }
}

/// Precompute the set of arena node indices carrying a regex `Capture` predicate for O(1) Pass-2 lookup.
pub(super) fn collect_captured_nodes(nodes: &[StepNode]) -> FxHashSet<Count> {
    nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node_capture_presence(node) == SetMembership::In)
        .map(|(idx, _)| Count(idx))
        .collect()
}

/// Resolve the self-capture name available for self-node condition folding on `node_idx`.
pub(super) fn node_self_capture(node_idx: Count, node: &StepNode) -> SelfCapture {
    match node.binding {
        VarBinding::Bound(var) => SelfCapture::Named(graph::format_var_capture(var)),
        VarBinding::Unbound => {
            if node_idx == Count::ZERO {
                SelfCapture::Named(CaptureName::from(ROOT_CAPTURE))
            } else {
                SelfCapture::None
            }
        }
    }
}

/// Resolve the effective `FoldStage` for node `node_idx` inside a selector of `root_stage`.
pub(super) const fn effective_node_stage(root_stage: &Stage, node_idx: Count) -> FoldStage {
    if node_idx.0 == 0_usize {
        match root_stage {
            Stage::GlobOnly => FoldStage::GlobOnly,
            Stage::Contents => FoldStage::Contents,
            Stage::Line(_) => FoldStage::Line,
            Stage::Ast => FoldStage::Ast,
        }
    } else if matches!(root_stage, Stage::Line(_)) {
        FoldStage::Line
    } else {
        FoldStage::Ast
    }
}

/// Collect capture names referenced by unfolded (residual) `node.conds` on one node.
fn collect_residual_node_cond_captures<'a>(
    root_stage: &Stage,
    node_idx: Count,
    node: &'a StepNode,
) -> Vec<&'a CaptureName> {
    if node.conds.is_empty() {
        return Vec::new();
    }
    let stage = effective_node_stage(root_stage, node_idx);
    let self_cap = node_self_capture(node_idx, node);
    let folder = match node_capture_presence(node) {
        SetMembership::In => fold::try_fold_captured_self_cond,
        SetMembership::NotIn => fold::try_fold_self_cond,
    };
    let mut caps = Vec::with_capacity(node.conds.len());
    for cond in &node.conds {
        let outcome = match &self_cap {
            SelfCapture::Named(cap) => folder(stage, cap, cond),
            SelfCapture::None => SelectFoldOutcome::Residual,
        };
        if matches!(outcome, SelectFoldOutcome::Residual) {
            caps.extend(fold::collect_expr_captures(&cond.lhs));
            caps.extend(fold::collect_expr_captures(&cond.rhs));
        }
    }
    caps
}

/// Collect capture names referenced by both sides of a `FactCondition`.
fn collect_fact_cond_captures(cond: &FactCondition) -> Vec<&CaptureName> {
    let mut caps = fold::collect_expr_captures(&cond.lhs);
    caps.extend(fold::collect_expr_captures(&cond.rhs));
    caps
}

/// Validate arena bounds, budgets, stage compatibility, and edge axes before single-file lowering.
pub(super) fn validate_selector_clause(selector: &Selector) -> Result<(), ArenaLowerError> {
    match selector.fault {
        BuilderFault::Clear => {}
        BuilderFault::OrderedTextModifier => {
            return Err(ArenaLowerError::OrderedTextModifierForbidden);
        }
        BuilderFault::NestedBranchLanguage => {
            return Err(ArenaLowerError::NestedBranchLanguageForbidden);
        }
        BuilderFault::NestedBranchFileFilter => {
            return Err(ArenaLowerError::NestedBranchFileFilterForbidden);
        }
        BuilderFault::NestedBranchLineScope => {
            return Err(ArenaLowerError::NestedBranchLineScopeForbidden);
        }
        BuilderFault::VarOverflow => {
            return Err(ArenaLowerError::BudgetExceeded);
        }
    }
    if !selector.dir_has_files.is_empty() || !selector.dir_no_files.is_empty() {
        return Err(ArenaLowerError::InvalidStagePredicate);
    }
    let node_count = selector.arena.nodes.len();
    if node_count == 0_usize || selector.arena.cursor.0 >= node_count {
        return Err(ArenaLowerError::InvalidArena);
    }
    if node_count > MAX_ARENA_NODES {
        return Err(ArenaLowerError::BudgetExceeded);
    }
    for edge in &selector.arena.edges {
        if edge.owner.0 >= node_count || edge.target.0 >= node_count {
            return Err(ArenaLowerError::InvalidArena);
        }
    }
    match selector.stage {
        Stage::GlobOnly => {
            let Some(root) = selector.arena.nodes.first() else {
                return Err(ArenaLowerError::InvalidArena);
            };
            if !selector.arena.edges.is_empty()
                || !root.auto_tests.is_empty()
                || !root.file_tests.is_empty()
                || !root.line_tests.is_empty()
                || !root.joins.is_empty()
            {
                return Err(ArenaLowerError::InvalidStagePredicate);
            }
        }
        Stage::Contents => {
            let Some((root, rest)) = selector.arena.nodes.split_first() else {
                return Err(ArenaLowerError::InvalidArena);
            };
            if !root.auto_tests.is_empty() || !root.line_tests.is_empty() || !root.joins.is_empty()
            {
                return Err(ArenaLowerError::InvalidStagePredicate);
            }
            for node in rest {
                if !node.file_tests.is_empty() || !node.line_tests.is_empty() {
                    return Err(ArenaLowerError::InvalidStagePredicate);
                }
            }
        }
        Stage::Line(_) => {
            for node in &selector.arena.nodes {
                if !node.file_tests.is_empty() {
                    return Err(ArenaLowerError::InvalidStagePredicate);
                }
                if node.kinds != KindSelection::Any {
                    return Err(ArenaLowerError::InvalidLineEdge);
                }
            }
            for edge in &selector.arena.edges {
                if !matches!(edge.axis, ContextAxis::Prev | ContextAxis::Next)
                    || edge.path != ContextPath::Direct
                    || edge.key != StepKey::Auto
                {
                    return Err(ArenaLowerError::InvalidLineEdge);
                }
            }
        }
        Stage::Ast => {
            for node in &selector.arena.nodes {
                if !node.file_tests.is_empty() || !node.line_tests.is_empty() {
                    return Err(ArenaLowerError::InvalidStagePredicate);
                }
            }
        }
    }
    Ok(())
}

/// Collect the exact set of `CaptureName`s referenced after self-node condition folding.
pub(super) fn collect_referenced_captures(
    selector: &Selector,
    suppression: &SuppressionPolicy,
    extra_captures: &[CaptureName],
) -> FxHashSet<CaptureName> {
    let mut used = FxHashSet::with_hasher(FxBuildHasher);
    used.extend(extra_captures.iter().cloned());
    match &selector.emit_target {
        EmitTarget::Root | EmitTarget::First | EmitTarget::FullLine => {
            let root_cap = match selector.arena.nodes.first().map(|node| node.binding) {
                Some(VarBinding::Bound(var)) => graph::format_var_capture(var),
                Some(VarBinding::Unbound) | None => CaptureName::from(ROOT_CAPTURE),
            };
            used.extend([root_cap]);
        }
        EmitTarget::Var(v) | EmitTarget::FirstVar(v) | EmitTarget::LineVar(v) => {
            used.extend([graph::format_var_capture(*v)]);
        }
        EmitTarget::Span(a, b) => {
            used.extend([graph::format_var_capture(*a), graph::format_var_capture(*b)]);
        }
        EmitTarget::Bounds {
            primary,
            start,
            end,
        } => {
            used.extend([
                graph::format_var_capture(*primary),
                bound_capture(start).clone(),
                bound_capture(end).clone(),
            ]);
        }
        EmitTarget::Keyed { primary, key } => {
            used.extend([
                graph::format_var_capture(*primary),
                graph::format_var_capture(*key),
            ]);
        }
    }
    if let SuppressionPolicy::Scoped {
        scope: SuppressionScope::Binding(cap),
        ..
    } = suppression
    {
        used.extend([cap.clone()]);
    }
    used.extend(selector.conditions.iter().flat_map(|cond| {
        [
            graph::format_var_capture(cond.lhs.var),
            graph::format_var_capture(cond.rhs.var),
        ]
    }));
    used.extend(
        selector
            .or_groups
            .iter()
            .flat_map(|group| group.branches.iter())
            .flat_map(|branch| branch.iter())
            .flat_map(collect_fact_cond_captures)
            .cloned(),
    );
    used.extend(selector.payload_fields.iter().flat_map(|field| {
        match &field.value {
            EmitValue::Prop(prop) => vec![graph::format_var_capture(prop.var)],
            EmitValue::Expr(expr) => fold::collect_expr_captures(&expr.inner)
                .into_iter()
                .cloned()
                .collect(),
        }
    }));
    used.extend(
        selector
            .arena
            .edges
            .iter()
            .flat_map(|edge| match edge.key {
                StepKey::Auto => [None, None],
                StepKey::SameProp { owner, sibling, .. } => [
                    Some(graph::format_var_capture(owner)),
                    Some(graph::format_var_capture(sibling)),
                ],
            })
            .flatten(),
    );
    used.extend(selector.arena.nodes.iter().flat_map(|node| {
        node.joins
            .iter()
            .map(|join| graph::format_var_capture(join.other))
    }));
    used.extend(
        selector
            .arena
            .nodes
            .iter()
            .enumerate()
            .flat_map(|(idx, node)| {
                collect_residual_node_cond_captures(&selector.stage, Count(idx), node)
            })
            .cloned(),
    );
    used
}

fn rewrite_bound_root(bound: EmitBound, replacement: &CaptureName) -> EmitBound {
    let swap = |cap: CaptureName| {
        if cap.as_ref() == ROOT_VAR_CAPTURE {
            replacement.clone()
        } else {
            cap
        }
    };
    match bound {
        EmitBound::Start(c) => EmitBound::Start(swap(c)),
        EmitBound::End(c) => EmitBound::End(swap(c)),
        EmitBound::LineStart(c) => EmitBound::LineStart(swap(c)),
        EmitBound::NextLine(c) => EmitBound::NextLine(swap(c)),
    }
}

/// Rewrite a `SuppressionPolicy::Scoped` binding referencing `NodeVar::root()` (`_var_0`) to `replacement`.
fn rewrite_suppression_root(
    suppression: SuppressionPolicy,
    replacement: &CaptureName,
) -> SuppressionPolicy {
    match suppression {
        SuppressionPolicy::Scoped {
            argument,
            scope: SuppressionScope::Binding(cap),
        } if cap.as_ref() == ROOT_VAR_CAPTURE => SuppressionPolicy::Scoped {
            argument,
            scope: SuppressionScope::Binding(replacement.clone()),
        },
        other @ (SuppressionPolicy::None
        | SuppressionPolicy::Scoped { .. }
        | SuppressionPolicy::Comments { .. }
        | SuppressionPolicy::AuditComments { .. }) => other,
    }
}

/// Return whether `exclusions` mention at least two distinct named languages.
pub(super) fn has_multiple_named_languages(exclusions: &[Selector]) -> SetMembership {
    let mut first = &SelectorLanguage::Default;
    for excl in exclusions {
        if excl.language != SelectorLanguage::Default {
            if *first == SelectorLanguage::Default {
                first = &excl.language;
            } else if *first != excl.language {
                return SetMembership::In;
            }
        }
    }
    SetMembership::NotIn
}

/// Return whether any positive arm in `matches` requires unified Stage-2 lowering.
///
/// When raised, every positive arm of the same rule lowers through Stage-2 so Stage-2's
/// deduplicator sees all alternatives together and never splits a single rule across Stage-1
/// and Stage-2.
pub(super) fn query_needs_stage_two(
    matches: &[Arm],
    multi_named_excls: SetMembership,
) -> SetMembership {
    if matches.iter().any(|arm| match arm {
        Arm::Group(_) | Arm::Cross(_) => true,
        Arm::Single(sel) => {
            !sel.dir_has_files.is_empty()
                || !sel.dir_no_files.is_empty()
                || !sel.payload_fields.is_empty()
                || (sel.language == SelectorLanguage::Default
                    && multi_named_excls == SetMembership::In)
        }
    }) {
        SetMembership::In
    } else {
        SetMembership::NotIn
    }
}

/// Deduplicate `items` in deterministic first-seen order without cloning elements.
pub(super) fn dedup_preserving_order<T: Eq + Hash>(items: Vec<T>) -> Vec<T> {
    let mut seen: FxHashSet<&T> = FxHashSet::with_capacity_and_hasher(items.len(), FxBuildHasher);
    let keep: Vec<SetMembership> = items
        .iter()
        .map(|item| {
            if seen.insert(item) {
                SetMembership::In
            } else {
                SetMembership::NotIn
            }
        })
        .collect();
    drop(seen);
    items
        .into_iter()
        .zip(keep)
        .filter_map(|(item, flag)| (flag == SetMembership::In).then_some(item))
        .collect()
}

/// Enforce the hard aggregate Stage-2 `(positive_arm, exclusion)` expansion ceiling before building `NotExists` subtrees.
pub(super) fn check_stage_two_exclusion_budget(
    compares: &[CompareArmEntry],
    exclusions: &[Selector],
) -> Result<(), ArenaLowerError> {
    let mut total_span = 0_usize;
    let mut default_span = 0_usize;
    let mut by_lang: FxHashMap<&SelectorLanguage, Count> =
        FxHashMap::with_capacity_and_hasher(compares.len(), FxBuildHasher);
    for entry in compares {
        if entry.anchor_kind != AnchorKind::Span {
            continue;
        }
        total_span = total_span
            .checked_add(1_usize)
            .ok_or(ArenaLowerError::BudgetExceeded)?;
        if entry.language == SelectorLanguage::Default {
            default_span = default_span
                .checked_add(1_usize)
                .ok_or(ArenaLowerError::BudgetExceeded)?;
        } else {
            let slot = by_lang.entry(&entry.language).or_insert(Count(0_usize));
            slot.0 = slot
                .0
                .checked_add(1_usize)
                .ok_or(ArenaLowerError::BudgetExceeded)?;
        }
    }
    let mut total_pairs = 0_usize;
    for excl in exclusions {
        let compat = if excl.language == SelectorLanguage::Default {
            total_span
        } else {
            let lang_count = match by_lang.get(&excl.language) {
                Some(count) => count.0,
                None => 0_usize,
            };
            default_span
                .checked_add(lang_count)
                .ok_or(ArenaLowerError::BudgetExceeded)?
        };
        total_pairs = total_pairs
            .checked_add(compat)
            .ok_or(ArenaLowerError::BudgetExceeded)?;
        if total_pairs > MAX_STAGE2_EXCLUSION_PAIRS {
            return Err(ArenaLowerError::BudgetExceeded);
        }
    }
    Ok(())
}

/// Bind or rewrite explicit `NodeVar::root()` (`_var_0`) references onto the selector's root node and suppression policy.
pub(super) fn normalize_root_var_references(
    mut selector: Selector,
    mut suppression: SuppressionPolicy,
    extra_captures: &[CaptureName],
) -> Result<NormalizedRootSelector, ArenaLowerError> {
    if selector
        .arena
        .nodes
        .iter()
        .skip(1_usize)
        .any(|node| node.binding == VarBinding::Bound(NodeVar::root()))
    {
        return Err(ArenaLowerError::NonRootNodeRootBindingForbidden);
    }
    let root_binding = match selector.arena.nodes.first() {
        Some(node) => node.binding,
        None => {
            return Ok(NormalizedRootSelector {
                selector,
                suppression,
            });
        }
    };
    match root_binding {
        VarBinding::Bound(existing) if existing == NodeVar::root() => Ok(NormalizedRootSelector {
            selector,
            suppression,
        }),
        VarBinding::Unbound => {
            let used = collect_referenced_captures(&selector, &suppression, extra_captures);
            let root_var_cap = CaptureName::from(ROOT_VAR_CAPTURE);
            let cond_refs_root = selector
                .arena
                .nodes
                .iter()
                .flat_map(|node| node.conds.iter())
                .flat_map(|cond| {
                    fold::collect_expr_captures(&cond.lhs)
                        .into_iter()
                        .chain(fold::collect_expr_captures(&cond.rhs))
                })
                .any(|cap| cap == &root_var_cap);
            if (used.contains(&root_var_cap) || cond_refs_root)
                && let Some(root) = selector.arena.nodes.first_mut()
            {
                root.binding = VarBinding::Bound(NodeVar::root());
            }
            Ok(NormalizedRootSelector {
                selector,
                suppression,
            })
        }
        VarBinding::Bound(existing) => {
            let replacement = graph::format_var_capture(existing);
            let swap_var = |v: NodeVar| if v == NodeVar::root() { existing } else { v };
            selector.arena.nodes = mem::take(&mut selector.arena.nodes)
                .into_iter()
                .map(|mut node| {
                    for join in &mut node.joins {
                        join.other = swap_var(join.other);
                    }
                    node.conds = mem::take(&mut node.conds)
                        .into_iter()
                        .map(|cond| canon_expr::rewrite_fact_cond_root(cond, &replacement))
                        .collect::<Result<Vec<_>, ArenaLowerError>>()?;
                    Ok(node)
                })
                .collect::<Result<Vec<_>, ArenaLowerError>>()?;
            for edge in &mut selector.arena.edges {
                if let StepKey::SameProp {
                    owner,
                    sibling,
                    property,
                } = edge.key
                {
                    edge.key = StepKey::SameProp {
                        owner: swap_var(owner),
                        sibling: swap_var(sibling),
                        property,
                    };
                }
            }
            for cond in &mut selector.conditions {
                cond.lhs.var = swap_var(cond.lhs.var);
                cond.rhs.var = swap_var(cond.rhs.var);
            }
            selector.or_groups = mem::take(&mut selector.or_groups)
                .into_iter()
                .map(|group| canon_expr::rewrite_disjunction_root(group, &replacement))
                .collect::<Result<Vec<_>, ArenaLowerError>>()?;
            selector.emit_target = match selector.emit_target {
                EmitTarget::Root => EmitTarget::Root,
                EmitTarget::First => EmitTarget::First,
                EmitTarget::FullLine => EmitTarget::FullLine,
                EmitTarget::FirstVar(v) => EmitTarget::FirstVar(swap_var(v)),
                EmitTarget::LineVar(v) => EmitTarget::LineVar(swap_var(v)),
                EmitTarget::Var(v) => EmitTarget::Var(swap_var(v)),
                EmitTarget::Span(a, b) => EmitTarget::Span(swap_var(a), swap_var(b)),
                EmitTarget::Bounds {
                    primary,
                    start,
                    end,
                } => EmitTarget::Bounds {
                    primary: swap_var(primary),
                    start: rewrite_bound_root(start, &replacement),
                    end: rewrite_bound_root(end, &replacement),
                },
                EmitTarget::Keyed { primary, key } => EmitTarget::Keyed {
                    primary: swap_var(primary),
                    key: swap_var(key),
                },
            };
            suppression = rewrite_suppression_root(suppression, &replacement);
            Ok(NormalizedRootSelector {
                selector,
                suppression,
            })
        }
    }
}
