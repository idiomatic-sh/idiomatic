//! Window-series preorder keys, child-count/op collection, and group-window planning.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    BoundLookup, CompiledStreamCond, EvalInt, EvalReject, GroupWinTask, IdxRange, OpEntry,
    PoolRange, PoolSlotIdx, PreorderKey,
};
use super::super::types::{
    BindingSource, FactRow, GroupWinPlan, GroupWinTaskCollector, RowBindings, WinScalar,
};
use super::{EvaluatorStreamService, deferred, extent, policy, prop_eval, scalars};
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::concepts::program_ir::schema::{AncCountQuery, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;

/// High-water retain capacity for reusable stream/window scratch buffers.
const SCRATCH_RETAIN_CAP: usize = 64;

/// Return whether any branch of `or_group` contains a file-stream condition.
pub(super) fn or_group_has_file_stream(or_group: &CompiledOrGroup) -> Flag {
    if or_group
        .0
        .iter()
        .flat_map(|branch| branch.iter())
        .any(|cond| cond.meta.has_file_stream == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Compute the preorder sort key for `row` based on capture slot 0 inside `binding_pool`.
pub(super) fn row_preorder_key<N>(row: FactRow<N>, binding_pool: &[BoundSlot<N>]) -> PreorderKey
where
    N: Copy,
{
    match policy::find_bound_slot(row.bindings.view(binding_pool), Count(0)) {
        BoundLookup::Found(slot0) => policy::binding_order(&slot0),
        BoundLookup::Absent => PreorderKey {
            start: Offset(u32::MAX),
            inv_end: Offset(u32::MAX),
        },
    }
}

/// Partition hit headers stably so clauses requiring CFG flow queries execute before non-CFG clauses.
pub(super) fn sort_cfg_hits_first(clauses: &[CompiledClause], headers: &mut [HitHeader]) {
    let cfg_count = headers
        .iter()
        .filter(|hit| {
            clauses
                .get(hit.clause.0)
                .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
        })
        .count();
    if cfg_count == 0 || cfg_count == headers.len() {
        return;
    }
    let mut non_cfg = Vec::with_capacity(headers.len() - cfg_count);
    let mut write = 0_usize;
    for read in 0..headers.len() {
        let Some(&header) = headers.get(read) else {
            break;
        };
        if clauses
            .get(header.clause.0)
            .is_some_and(|clause| clause.needs_cfg == Flag::Raised)
        {
            if let Some(dst) = headers.get_mut(write) {
                *dst = header;
            }
            write += 1;
        } else {
            non_cfg.push(header);
        }
    }
    if let Some(tail) = headers.get_mut(write..) {
        tail.copy_from_slice(&non_cfg);
    }
}

impl<'a> GroupWinTaskCollector<'a> {
    /// Collect all `Maximum`/`DistinctCount` tasks in `expr` without evaluating rows.
    fn collect_expr(&mut self, expr: &'a MatchValue) {
        self.stack.clear();
        if self.stack.capacity() > SCRATCH_RETAIN_CAP {
            self.stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.stack.push(expr);
        while let Some(cur) = self.stack.pop() {
            match cur {
                MatchValue::Maximum(series) => {
                    let rx_offset = self.rx_cursor;
                    self.rx_cursor.0 += scalars::count_expr_regexes(cur).0;
                    self.tasks.push(GroupWinTask::Max { series, rx_offset });
                }
                MatchValue::DistinctCount(series) => {
                    let rx_offset = self.rx_cursor;
                    self.rx_cursor.0 += scalars::count_expr_regexes(cur).0;
                    self.tasks
                        .push(GroupWinTask::Distinct { series, rx_offset });
                }
                MatchValue::CountMatches(..) | MatchValue::DistinctMatches(..) => {
                    self.rx_cursor.0 += 1;
                    scalars::push_compound_children(cur, &mut self.stack);
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::Tuple(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::StripPrefix(..)
                | MatchValue::StripSuffix(..)
                | MatchValue::Concat(..)
                | MatchValue::Lower(_)
                | MatchValue::NaturalKey(_)
                | MatchValue::CharLen(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_)
                | MatchValue::Add(..)
                | MatchValue::Subtract(..) => scalars::push_compound_children(cur, &mut self.stack),
            }
        }
    }
}

impl<'s, Owner, T, H> EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Populate `self.bufs.eval.ops` directly from precomputed `op_slots` without AST traversal.
    #[inline]
    pub(super) fn collect_ops_for_slots(
        &mut self,
        op_slots: &[Count],
        source: BindingSource<'_, T::Node>,
    ) {
        if !self.bufs.eval.ops.is_empty() {
            self.bufs.eval.ops.clear();
            if self.bufs.eval.ops.capacity() > SCRATCH_RETAIN_CAP {
                self.bufs.eval.ops.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if op_slots.is_empty() {
            return;
        }
        let view = source.bindings_view(&self.bufs.binding_pool);
        for &slot in op_slots {
            if let BoundLookup::Found(bound) = policy::find_bound_slot(view, slot)
                && let DirectBoundNode::Node(node) = bound.node
                && let NodeOperator::Present { span, .. } = self.tree.operator(node)
            {
                self.bufs.eval.ops.push(OpEntry { slot, span });
            }
        }
    }

    /// Populate `self.bufs.eval.ops` for one expression `expr` against `bindings`.
    pub(super) fn collect_ops_for_expr(
        &mut self,
        expr: &MatchValue,
        bindings: RowBindings<T::Node>,
    ) {
        self.bufs.eval.ops.clear();
        if self.bufs.eval.ops.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.ops.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.bufs.eval.op_slots.clear();
        if self.bufs.eval.op_slots.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.op_slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        prop_eval::collect_op_slots(expr, &mut self.bufs.eval.op_slots);
        let view = bindings.view(&self.bufs.binding_pool);
        for &slot in &self.bufs.eval.op_slots {
            if let BoundLookup::Found(bound) = policy::find_bound_slot(view, slot)
                && let DirectBoundNode::Node(node) = bound.node
                && let NodeOperator::Present { span, .. } = self.tree.operator(node)
            {
                self.bufs.eval.ops.push(OpEntry { slot, span });
            }
        }
    }

    /// Count direct children of `node` whose AST kind is in `kinds` using O(1) `kind_set` probes.
    fn count_matching_children(&mut self, node: T::Node, kinds: &[KindBits]) -> Count {
        self.bufs.eval.children.0.clear();
        if self.bufs.eval.children.0.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.children.0.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.bufs.eval.kind_set.clear();
        if self.bufs.eval.kind_set.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.kind_set.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.bufs.eval.kind_set.extend(kinds.iter().copied());
        self.tree.children(node, &mut self.bufs.eval.children);
        let mut matched = 0_usize;
        for &child in &self.bufs.eval.children.0 {
            if FxHashSet::contains(&self.bufs.eval.kind_set, &self.tree.node(child).kind) {
                matched += 1;
            }
        }
        Count(matched)
    }

    /// Iteratively collect `ChildCount` values for one `expr` in expression traversal order.
    fn collect_child_counts_expr(
        &mut self,
        expr: &'s MatchValue,
        source: BindingSource<'_, T::Node>,
    ) {
        self.bufs.eval.expr_stack.clear();
        if self.bufs.eval.expr_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.expr_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.bufs.eval.expr_stack.push(expr);
        while let Some(cur) = self.bufs.eval.expr_stack.pop() {
            if let MatchValue::ChildCount(slot, kinds) = cur {
                let count = match policy::find_bound_slot(
                    source.bindings_view(&self.bufs.binding_pool),
                    *slot,
                ) {
                    BoundLookup::Found(bound) => match bound.node {
                        DirectBoundNode::Node(node) => self.count_matching_children(node, kinds).0,
                        DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => 0_usize,
                    },
                    BoundLookup::Absent => 0_usize,
                };
                let val = match i64::try_from(count) {
                    Ok(num) => EvalInt(num),
                    Err(_) => EvalInt(i64::MAX),
                };
                self.bufs.eval.child_counts.push(val);
            } else {
                scalars::push_all_value_children(cur, &mut self.bufs.eval.expr_stack);
            }
        }
    }

    /// Populate `self.bufs.eval.child_counts` for `cond` only when `has_child_counts` is raised.
    #[inline]
    pub(super) fn collect_child_counts_for_cond(
        &mut self,
        cond: &'s CompiledCondition,
        source: BindingSource<'_, T::Node>,
    ) {
        if !self.bufs.eval.child_counts.is_empty() {
            self.bufs.eval.child_counts.clear();
            if self.bufs.eval.child_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.bufs.eval.child_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if cond.meta.has_child_counts == Flag::Raised {
            self.collect_child_counts_expr(&cond.condition.left, source);
            self.collect_child_counts_expr(&cond.condition.right, source);
        }
    }

    /// Populate `self.bufs.eval.child_counts` for one expression `expr` against `bindings`.
    pub(super) fn collect_child_counts_for_expr(
        &mut self,
        expr: &'s MatchValue,
        bindings: RowBindings<T::Node>,
    ) {
        if !self.bufs.eval.child_counts.is_empty() {
            self.bufs.eval.child_counts.clear();
            if self.bufs.eval.child_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.bufs.eval.child_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        self.collect_child_counts_expr(
            expr,
            BindingSource::Pooled {
                bindings,
                anc_counts: PoolRange {
                    start: PoolSlotIdx(0_u32),
                    end: PoolSlotIdx(0_u32),
                },
            },
        );
    }

    /// Evaluate one pre-collected group-window aggregate task across all `rows`.
    fn eval_group_win_task(
        &mut self,
        task: GroupWinTask<'s>,
        rows: &[FactRow<T::Node>],
        anc_count_queries: &[AncCountQuery],
        expr_regexes: &[CompiledRegex],
    ) -> Result<WinScalar, EvalReject> {
        match task {
            GroupWinTask::Max {
                series: Series::Value(expr),
                rx_offset,
            } => {
                let mut best: Option<WinScalar> = None;
                for &row in rows {
                    let mut rx = rx_offset;
                    let val =
                        self.eval_row_scalar(expr, row, anc_count_queries, expr_regexes, &mut rx)?;
                    if best
                        .as_ref()
                        .is_none_or(|cur| val.cmp(cur) == Ordering::Greater)
                    {
                        best = Some(val);
                    }
                }
                best.ok_or(EvalReject::Undefined)
            }
            GroupWinTask::Max { series, .. } => {
                deferred::eval_series(series, rows, &self.bufs.binding_pool, &self.bufs.fact_pool)?
                    .into_iter()
                    .max()
                    .map(WinScalar::Number)
                    .ok_or(EvalReject::Undefined)
            }
            GroupWinTask::Distinct { series, rx_offset } => {
                self.bufs.eval.distinct_keys.clear();
                if self.bufs.eval.distinct_keys.capacity() > SCRATCH_RETAIN_CAP {
                    self.bufs.eval.distinct_keys.shrink_to(SCRATCH_RETAIN_CAP);
                }
                if let Series::Value(expr) = series {
                    for &row in rows {
                        let mut rx = rx_offset;
                        let val = self.eval_row_scalar(
                            expr,
                            row,
                            anc_count_queries,
                            expr_regexes,
                            &mut rx,
                        )?;
                        self.bufs.eval.distinct_keys.extend([val]);
                    }
                } else {
                    for item in deferred::eval_series(
                        series,
                        rows,
                        &self.bufs.binding_pool,
                        &self.bufs.fact_pool,
                    )? {
                        self.bufs
                            .eval
                            .distinct_keys
                            .extend([WinScalar::Number(item)]);
                    }
                }
                let Ok(num) = i64::try_from(self.bufs.eval.distinct_keys.len()) else {
                    return Err(EvalReject::Undefined);
                };
                Ok(WinScalar::Number(EvalInt(num)))
            }
        }
    }

    /// Evaluate all collected tasks for one group-window condition and append into `values`.
    fn append_group_cond_values(
        &mut self,
        tasks: &[GroupWinTask<'s>],
        rows: &[FactRow<T::Node>],
        anc_count_queries: &[AncCountQuery],
        expr_regexes: &[CompiledRegex],
        values: &mut Vec<Result<WinScalar, EvalReject>>,
    ) {
        for &task in tasks {
            values.push(self.eval_group_win_task(task, rows, anc_count_queries, expr_regexes));
        }
    }

    /// Precompute all group-window aggregates for `clause` into one flat `GroupWinPlan`.
    pub(super) fn compute_group_wins(
        &mut self,
        clause: &'s CompiledClause,
        rows: &[FactRow<T::Node>],
    ) -> GroupWinPlan<'s> {
        if clause.conditions.iter().any(|cond| {
            cond.meta.has_group_win == Flag::Raised && cond.meta.needs_lines == Flag::Raised
        }) {
            extent::populate_lines(self.bufs.source, &mut self.bufs.line_starts);
        }
        let mut conds = Vec::with_capacity(clause.conditions.len());
        let mut values = Vec::with_capacity(clause.conditions.len());
        let mut collector = GroupWinTaskCollector {
            tasks: Vec::new(),
            rx_cursor: Count(0),
            stack: Vec::new(),
        };
        for cond in &clause.conditions {
            if cond.meta.has_group_win == Flag::Lowered {
                continue;
            }
            collector.tasks.clear();
            if collector.tasks.capacity() > SCRATCH_RETAIN_CAP {
                collector.tasks.shrink_to(SCRATCH_RETAIN_CAP);
            }
            collector.rx_cursor = Count(0);
            collector.collect_expr(&cond.condition.left);
            collector.collect_expr(&cond.condition.right);
            let start = Count(values.len());
            self.append_group_cond_values(
                &collector.tasks,
                rows,
                &clause.anc_count_queries,
                &cond.expr_regexes,
                &mut values,
            );
            conds.push(CompiledStreamCond {
                cond,
                range: IdxRange {
                    start,
                    end: Count(values.len()),
                },
            });
        }
        GroupWinPlan { conds, values }
    }
}
