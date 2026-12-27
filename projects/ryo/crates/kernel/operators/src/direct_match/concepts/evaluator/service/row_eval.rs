//! Tree-backed per-row fact materialization, condition stepping, and annotation collection helpers.

use super::super::types::{EvalCtx, EvalReject, FactEntry, FactRow, OpEntry};
use super::window::GroupWinResult;
use super::{condition, extent, scalars, window, window_eval};
use crate::direct_match::schema::internal::{AncCountQuery, DirectBoundNode, SlotAncCount};
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, FileContext, SourceBytes,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{ScopedAnnotation, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{AnnotationKind, NodeOperator};
use ryo_language::{ByteSpan, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{BoundPathQuery, MatchValue};
use ryo_table::table::types::Count;
use std::mem;

/// Outcome of advancing one condition row before flow-path queries.
pub(super) enum RowStep<'c, N> {
    /// Row satisfied the condition (or deferred to a window pass) and remains active.
    Keep(FactRow<N>),
    /// Row requires a control-flow reachability query before continuing.
    PathQuery {
        /// Active row awaiting flow-path witness expansion.
        row: FactRow<N>,
        /// Capture slot receiving the witness span.
        slot: Count,
        /// Property key recorded in `row.facts`.
        property: SyntaxProperty,
        /// Syntax node anchoring the flow region.
        entry_node: N,
        /// Materialized entry fact value.
        val: SyntaxValue,
        /// Owner byte span of the bound slot.
        span: ByteSpan,
        /// Path reachability query to evaluate.
        query: &'c BoundPathQuery,
    },
    /// Row failed the condition or expanded into `work` and needs no further handling here.
    Done,
}

/// Borrowed file metadata, source bytes, and lazy line-start index for per-row evaluation.
pub(super) struct RowFileEnv<'a> {
    /// File path and attribute metadata.
    pub(super) file: FileContext<'a>,
    /// Raw file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// Lazily populated physical line-start byte offsets.
    pub(super) line_starts: &'a mut Vec<Count>,
}

/// Outcome of looking up one capture slot inside a `BoundSlot` slice.
#[derive(Clone, Copy)]
pub(super) enum BoundLookup<N> {
    /// Capture slot was not bound on this row.
    Absent,
    /// Bound capture slot entry.
    Found(BoundSlot<N>),
}

/// Look up `slot` inside `bindings`.
#[inline]
pub(super) fn find_bound<N>(bindings: &[BoundSlot<N>], slot: Count) -> BoundLookup<N>
where
    N: Copy,
{
    match bindings.iter().find(|entry| entry.slot == slot).copied() {
        Some(bound) => BoundLookup::Found(bound),
        None => BoundLookup::Absent,
    }
}

/// Return whether `(slot, prop)` has already been materialized in `facts`.
#[inline]
pub(super) fn has_fact(facts: &[FactEntry], slot: Count, prop: SyntaxProperty) -> Flag {
    if facts
        .iter()
        .any(|fact| fact.slot == slot && fact.prop == prop)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether any precomputed group-window condition requires the physical line index.
pub(super) fn wins_need_lines(wins: &[GroupWinResult<'_>]) -> Flag {
    if wins.iter().any(|win| {
        let cond = match win {
            GroupWinResult::Int(win_val) => win_val.cond,
            GroupWinResult::Scalars { cond, .. } => cond,
        };
        condition::needs_line_index(&cond.condition.left) == Flag::Raised
            || condition::needs_line_index(&cond.condition.right) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Record exclusion entries for every expanded surviving row in `rows`.
pub(super) fn record_excluded_rows<N, F>(
    clause: &CompiledClause,
    rows: &mut Vec<FactRow<N>>,
    source: SourceBytes<'_>,
    out: &mut super::super::types::OutState<N, F>,
) where
    N: Copy,
{
    for row in rows.drain(..) {
        extent::record_excluded(clause, &row.bindings, source, out);
    }
}

/// Read one lazy syntax property from `tree` for the bound node or token in `bound`.
fn read_fact<T>(
    tree: &T,
    bound: BoundSlot<T::Node>,
    prop: SyntaxProperty,
) -> Result<SyntaxValue, WalkError>
where
    T: SyntaxTreeServicePort,
{
    match bound.node {
        DirectBoundNode::Node(node) => tree.fact(node, prop),
        DirectBoundNode::Token { owner, token } => tree.token_fact(owner, token, prop),
        DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
    }
}

/// Collect operator token spans referenced by `cond` into `out`.
fn collect_ops<T>(
    tree: &T,
    cond: &CompiledCondition,
    bindings: &[BoundSlot<T::Node>],
    out: &mut Vec<OpEntry>,
) where
    T: SyntaxTreeServicePort,
{
    out.clear();
    let mut slots = Vec::new();
    condition::collect_op_slots(&cond.condition.left, &mut slots);
    condition::collect_op_slots(&cond.condition.right, &mut slots);
    for slot in slots {
        if let BoundLookup::Found(bound) = find_bound(bindings, slot)
            && let DirectBoundNode::Node(node) = bound.node
            && let NodeOperator::Present { span, .. } = tree.operator(node)
        {
            out.push(OpEntry { slot, span });
        }
    }
}

/// Record annotations and enqueue child nodes in one pass over `children` (half the `tree.node` calls).
fn process_annotation_children<T>(
    tree: &T,
    children: &[T::Node],
    ann_kind: KindBits,
    owner: ByteSpan,
    acc: &mut Vec<ScopedAnnotation>,
    stack: &mut Vec<(T::Node, ByteSpan)>,
) where
    T: SyntaxTreeServicePort,
{
    let base = stack.len();
    for &child in children {
        let info = tree.node(child);
        if info.kind == ann_kind {
            acc.push(ScopedAnnotation {
                span: info.span,
                owner,
            });
        }
        stack.push((child, info.span));
    }
    if let Some(pushed) = stack.get_mut(base..) {
        pushed.reverse();
    }
}

/// Walk `tree` to collect all scoped annotations for lazy policy initialization.
pub(super) fn collect_annotations<T>(tree: &T) -> Vec<ScopedAnnotation>
where
    T: SyntaxTreeServicePort,
{
    match tree.annotation_kind() {
        AnnotationKind::Absent => Vec::new(),
        AnnotationKind::Kind(ann_kind) => {
            let (mut acc, root) = (Vec::new(), tree.root());
            let (mut stack, mut children) = (vec![(root, tree.node(root).span)], Vec::new());
            while let Some((node, owner)) = stack.pop() {
                children.clear();
                tree.children(node, &mut children);
                process_annotation_children(tree, &children, ann_kind, owner, &mut acc, &mut stack);
            }
            acc
        }
    }
}

/// Convert a condition evaluation outcome into `Flag`, surfacing `EvalReject::LibraryFault` loudly.
#[inline]
pub(super) const fn eval_result_to_flag(res: Result<(), EvalReject>) -> Result<Flag, WalkError> {
    match res {
        Ok(()) => Ok(Flag::Raised),
        Err(EvalReject::Undefined | EvalReject::Mismatch) => Ok(Flag::Lowered),
        Err(EvalReject::LibraryFault) => Err(WalkError::Library),
    }
}

/// Evaluate one non-expanding condition against `bindings`, materializing required facts lazily.
fn eval_simple<T>(
    tree: &T,
    cond: &CompiledCondition,
    bindings: &[BoundSlot<T::Node>],
    anc_counts: &[SlotAncCount],
    anc_count_queries: &[AncCountQuery],
    facts: &mut Vec<FactEntry>,
    env: &mut RowFileEnv<'_>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for read in &cond.reads {
        if has_fact(facts, read.slot, read.property) == Flag::Lowered {
            let BoundLookup::Found(bound) = find_bound(bindings, read.slot) else {
                return Ok(Flag::Lowered);
            };
            let val = read_fact(tree, bound, read.property)?;
            if matches!(val, SyntaxValue::Absent) {
                return Ok(Flag::Lowered);
            }
            facts.push(FactEntry {
                slot: read.slot,
                prop: read.property,
                val,
            });
        }
    }
    let starts = if condition::needs_line_index(&cond.condition.left) == Flag::Lowered
        && condition::needs_line_index(&cond.condition.right) == Flag::Lowered
    {
        &[][..]
    } else {
        extent::ensure_lines(env.source, env.line_starts)
    };
    let mut ops = Vec::new();
    collect_ops(tree, cond, bindings, &mut ops);
    let mut child_counts = Vec::new();
    window_eval::collect_child_counts_for(
        tree,
        &[&cond.condition.left, &cond.condition.right],
        bindings,
        &mut child_counts,
    );
    let ctx = EvalCtx {
        bindings,
        source: env.source,
        file: env.file,
        line_starts: starts,
        facts,
        ops: &ops,
        anc_counts,
        anc_count_queries,
        child_counts: &child_counts,
        window: Err(EvalReject::Undefined),
    };
    eval_result_to_flag(condition::eval_cond(cond, &ctx))
}

/// Evaluate one conjunctive branch inside an `or` group against `bindings`.
fn eval_or_branch<T>(
    tree: &T,
    branch: &[CompiledCondition],
    bindings: &[BoundSlot<T::Node>],
    anc_counts: &[SlotAncCount],
    anc_count_queries: &[AncCountQuery],
    facts: &mut Vec<FactEntry>,
    env: &mut RowFileEnv<'_>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for cond in branch {
        if eval_simple(
            tree,
            cond,
            bindings,
            anc_counts,
            anc_count_queries,
            facts,
            env,
        )? == Flag::Lowered
        {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Evaluate one disjunctive `or` group against `bindings`.
fn eval_or<T>(
    tree: &T,
    or_group: &CompiledOrGroup,
    bindings: &[BoundSlot<T::Node>],
    anc_counts: &[SlotAncCount],
    anc_count_queries: &[AncCountQuery],
    facts: &mut Vec<FactEntry>,
    env: &mut RowFileEnv<'_>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for branch in &or_group.0 {
        if eval_or_branch(
            tree,
            branch,
            bindings,
            anc_counts,
            anc_count_queries,
            facts,
            env,
        )? == Flag::Raised
        {
            return Ok(Flag::Raised);
        }
    }
    Ok(Flag::Lowered)
}

/// Evaluate all conditions and `or` groups of a simple non-expanding clause on one hit.
pub(super) fn eval_simple_clause<T>(
    tree: &T,
    clause: &CompiledClause,
    bindings: &[BoundSlot<T::Node>],
    anc_counts: &[SlotAncCount],
    scratch_facts: &mut Vec<FactEntry>,
    env: &mut RowFileEnv<'_>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    scratch_facts.clear();
    for cond in &clause.conditions {
        if eval_simple(
            tree,
            cond,
            bindings,
            anc_counts,
            &clause.anc_count_queries,
            scratch_facts,
            env,
        )? == Flag::Lowered
        {
            return Ok(Flag::Lowered);
        }
    }
    for or_group in &clause.or_groups {
        if eval_or(
            tree,
            or_group,
            bindings,
            anc_counts,
            &clause.anc_count_queries,
            scratch_facts,
            env,
        )? == Flag::Lowered
        {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Advance one candidate `FactRow` through a single compiled condition, handling collections and flow paths.
pub(super) fn step_row<'c, T>(
    tree: &T,
    cond: &'c CompiledCondition,
    anc_count_queries: &[AncCountQuery],
    mut row: FactRow<T::Node>,
    env: &mut RowFileEnv<'_>,
    work: &mut Vec<FactRow<T::Node>>,
) -> Result<RowStep<'c, T::Node>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for read in &cond.reads {
        if has_fact(&row.facts, read.slot, read.property) == Flag::Raised {
            continue;
        }
        let BoundLookup::Found(bound) = find_bound(&row.bindings, read.slot) else {
            return Ok(RowStep::Done);
        };
        let val = read_fact(tree, bound, read.property)?;
        if let MatchValue::Path(query) = &cond.condition.right {
            if !matches!(val, SyntaxValue::Number(_)) {
                return Ok(RowStep::Done);
            }
            let DirectBoundNode::Node(entry_node) = bound.node else {
                return Ok(RowStep::Done);
            };
            return Ok(RowStep::PathQuery {
                row,
                slot: read.slot,
                property: read.property,
                entry_node,
                val,
                span: ByteSpan {
                    start: bound.start,
                    end: bound.end,
                },
                query,
            });
        }
        if let SyntaxValue::Items(items) = &val
            && condition::is_collection_prop(read.property) == Flag::Raised
        {
            scalars::expand_collection_items(&row, read.slot, read.property, bound, items, work)?;
            return Ok(RowStep::Done);
        }
        row.facts.push(FactEntry {
            slot: read.slot,
            prop: read.property,
            val,
        });
    }
    if matches!(cond.condition.right, MatchValue::Path(_))
        || condition::has_window_expr(&cond.condition.left) == Flag::Raised
        || condition::has_window_expr(&cond.condition.right) == Flag::Raised
    {
        return Ok(RowStep::Keep(row));
    }
    let starts = if condition::needs_line_index(&cond.condition.left) == Flag::Lowered
        && condition::needs_line_index(&cond.condition.right) == Flag::Lowered
    {
        &[][..]
    } else {
        extent::ensure_lines(env.source, env.line_starts)
    };
    let mut ops = Vec::new();
    collect_ops(tree, cond, &row.bindings, &mut ops);
    let mut child_counts = Vec::new();
    window_eval::collect_child_counts_for(
        tree,
        &[&cond.condition.left, &cond.condition.right],
        &row.bindings,
        &mut child_counts,
    );
    let ctx = EvalCtx {
        bindings: &row.bindings,
        source: env.source,
        file: env.file,
        line_starts: starts,
        facts: &row.facts,
        ops: &ops,
        anc_counts: &row.anc_counts,
        anc_count_queries,
        child_counts: &child_counts,
        window: Err(EvalReject::Undefined),
    };
    if eval_result_to_flag(condition::eval_cond(cond, &ctx))? == Flag::Raised {
        Ok(RowStep::Keep(row))
    } else {
        Ok(RowStep::Done)
    }
}

/// Evaluate all precomputed group-window conditions against one grouped `row`.
pub(super) fn eval_window_row<T>(
    tree: &T,
    wins: &[GroupWinResult<'_>],
    anc_count_queries: &[AncCountQuery],
    row: &FactRow<T::Node>,
    file: FileContext<'_>,
    source: SourceBytes<'_>,
    starts: &[Count],
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    let mut ops = Vec::new();
    let mut child_counts = Vec::new();
    for win in wins {
        let matched = match win {
            GroupWinResult::Int(win_val) => {
                collect_ops(tree, win_val.cond, &row.bindings, &mut ops);
                window_eval::collect_child_counts_for(
                    tree,
                    &[&win_val.cond.condition.left, &win_val.cond.condition.right],
                    &row.bindings,
                    &mut child_counts,
                );
                let ctx = EvalCtx {
                    bindings: &row.bindings,
                    source,
                    file,
                    line_starts: starts,
                    facts: &row.facts,
                    ops: &ops,
                    anc_counts: &row.anc_counts,
                    anc_count_queries,
                    child_counts: &child_counts,
                    window: win_val.value,
                };
                eval_result_to_flag(condition::eval_cond(win_val.cond, &ctx))?
            }
            GroupWinResult::Scalars { cond, values } => {
                collect_ops(tree, cond, &row.bindings, &mut ops);
                window_eval::collect_child_counts_for(
                    tree,
                    &[&cond.condition.left, &cond.condition.right],
                    &row.bindings,
                    &mut child_counts,
                );
                let ctx = EvalCtx {
                    bindings: &row.bindings,
                    source,
                    file,
                    line_starts: starts,
                    facts: &row.facts,
                    ops: &ops,
                    anc_counts: &row.anc_counts,
                    anc_count_queries,
                    child_counts: &child_counts,
                    window: Err(EvalReject::Undefined),
                };
                eval_result_to_flag(condition::eval_cond_with_windows(cond, &ctx, values))?
            }
        };
        if matched == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Preload lazy syntax facts needed by a single condition inside a stream `or` branch.
fn preload_cond_facts<T>(
    tree: &T,
    cond: &CompiledCondition,
    row: &mut FactRow<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    for read in &cond.reads {
        if has_fact(&row.facts, read.slot, read.property) == Flag::Raised {
            continue;
        }
        if let BoundLookup::Found(bound) = find_bound(&row.bindings, read.slot) {
            let val = read_fact(tree, bound, read.property)?;
            row.facts.push(FactEntry {
                slot: read.slot,
                prop: read.property,
                val,
            });
        }
    }
    Ok(())
}

/// Preload lazy syntax facts for every condition in one `or` branch.
fn preload_branch_facts<T>(
    tree: &T,
    branch: &[CompiledCondition],
    row: &mut FactRow<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    for cond in branch {
        preload_cond_facts(tree, cond, row)?;
    }
    Ok(())
}

/// Preload lazy syntax facts needed by a file-stream `or` group before stream evaluation.
fn preload_or_group_facts<T>(
    tree: &T,
    or_group: &CompiledOrGroup,
    row: &mut FactRow<T::Node>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    for branch in &or_group.0 {
        preload_branch_facts(tree, branch, row)?;
    }
    Ok(())
}

/// Preload facts for `or_group` across all surviving `rows`.
fn preload_rows_for_or_group<T>(
    tree: &T,
    or_group: &CompiledOrGroup,
    rows: &mut [FactRow<T::Node>],
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    for row in rows {
        preload_or_group_facts(tree, or_group, row)?;
    }
    Ok(())
}

/// Filter `rows` through one non-stream `or_group`, swapping survivors back into `rows`.
fn filter_rows_by_or_group<T>(
    tree: &T,
    or_group: &CompiledOrGroup,
    anc_count_queries: &[AncCountQuery],
    rows: &mut Vec<FactRow<T::Node>>,
    next: &mut Vec<FactRow<T::Node>>,
    env: &mut RowFileEnv<'_>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    next.clear();
    for mut row in rows.drain(..) {
        if eval_or(
            tree,
            or_group,
            &row.bindings,
            &row.anc_counts,
            anc_count_queries,
            &mut row.facts,
            env,
        )? == Flag::Raised
        {
            next.push(row);
        }
    }
    mem::swap(rows, next);
    Ok(())
}

/// Filter `rows` through all non-stream `or` groups of `clause`, preloading facts for stream groups.
pub(super) fn filter_or_groups<T>(
    tree: &T,
    clause: &CompiledClause,
    rows: &mut Vec<FactRow<T::Node>>,
    next: &mut Vec<FactRow<T::Node>>,
    env: &mut RowFileEnv<'_>,
) -> Result<(), WalkError>
where
    T: SyntaxTreeServicePort,
{
    for or_group in &clause.or_groups {
        if rows.is_empty() {
            break;
        }
        if window::or_group_has_file_stream(or_group) == Flag::Raised {
            preload_rows_for_or_group(tree, or_group, rows)?;
            continue;
        }
        filter_rows_by_or_group(tree, or_group, &clause.anc_count_queries, rows, next, env)?;
    }
    Ok(())
}
