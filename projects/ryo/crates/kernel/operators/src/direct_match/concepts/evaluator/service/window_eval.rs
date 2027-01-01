//! Tree-backed child-count, operator-span, and group-window evaluation helpers.

use super::super::interface::EvaluatorServicePort;
use super::super::schema::{
    BindingsView, BoundLookup, EvalInt, EvalReject, GroupWinTask, OpEntry, StreamEnv, WindowValue,
};
use super::super::types::{
    BestWinScalar, EvalCtx, FactRow, GroupWinResult, GroupWinTaskCollector, WinScalar,
};
use super::{EvaluatorStreamService, condition, extent, policy, scalars, window};
use crate::direct_match::concepts::program_ir::schema::DirectBoundNode;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{CompiledClause, CompiledCondition};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;

/// High-water retain capacity for reusable stream/window scratch buffers.
const SCRATCH_RETAIN_CAP: usize = 64;

impl<'a> GroupWinTaskCollector<'a> {
    /// Reset accumulated tasks and collect all `Maximum`/`DistinctCount` tasks for `cond`.
    fn collect_cond(&mut self, cond: &'a CompiledCondition) {
        self.tasks.clear();
        if self.tasks.capacity() > SCRATCH_RETAIN_CAP {
            self.tasks.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.rx_cursor = Count(0);
        self.collect_expr(&cond.condition.left);
        self.collect_expr(&cond.condition.right);
    }

    /// Collect all `Maximum` and `DistinctCount` tasks in `expr` without evaluating rows.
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
                MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                    self.rx_cursor.0 += 1;
                    self.stack.push(inner);
                }
                MatchValue::Tuple(items) => self.stack.extend(items.iter().rev()),
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner) => self.stack.push(inner),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.stack.push(rhs);
                    self.stack.push(lhs);
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_) => {}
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
        bindings: BindingsView<'_, T::Node>,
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
        for &slot in op_slots {
            if let BoundLookup::Found(bound) = policy::find_bound_slot(bindings, slot)
                && let DirectBoundNode::Node(node) = bound.node
                && let NodeOperator::Present { span, .. } = self.tree.operator(node)
            {
                self.bufs.eval.ops.push(OpEntry { slot, span });
            }
        }
    }

    /// Populate `self.bufs.eval.ops` with operator token spans required by `MatchProperty::Op` reads.
    pub(super) fn collect_ops_for(
        &mut self,
        exprs: &[&MatchValue],
        bindings: BindingsView<'_, T::Node>,
    ) {
        self.bufs.eval.ops.clear();
        if self.bufs.eval.ops.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.ops.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.bufs.eval.op_slots.clear();
        if self.bufs.eval.op_slots.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.op_slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for expr in exprs {
            condition::collect_op_slots(expr, &mut self.bufs.eval.op_slots);
        }
        for &slot in &self.bufs.eval.op_slots {
            if let BoundLookup::Found(bound) = policy::find_bound_slot(bindings, slot)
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
        bindings: BindingsView<'_, T::Node>,
    ) {
        self.bufs.eval.expr_stack.clear();
        if self.bufs.eval.expr_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.expr_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.bufs.eval.expr_stack.push(expr);
        while let Some(cur) = self.bufs.eval.expr_stack.pop() {
            match cur {
                MatchValue::ChildCount(slot, kinds) => {
                    let count = match policy::find_bound_slot(bindings, *slot) {
                        BoundLookup::Found(bound) => match bound.node {
                            DirectBoundNode::Node(node) => {
                                self.count_matching_children(node, kinds).0
                            }
                            DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => 0_usize,
                        },
                        BoundLookup::Absent => 0_usize,
                    };
                    let val = match i64::try_from(count) {
                        Ok(num) => EvalInt(num),
                        Err(_) => EvalInt(i64::MAX),
                    };
                    self.bufs.eval.child_counts.push(val);
                }
                MatchValue::Maximum(Series::Value(inner))
                | MatchValue::DistinctCount(Series::Value(inner))
                | MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => self.bufs.eval.expr_stack.push(inner),
                MatchValue::Tuple(items) => self.bufs.eval.expr_stack.extend(items.iter().rev()),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.bufs.eval.expr_stack.push(rhs);
                    self.bufs.eval.expr_stack.push(lhs);
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::Maximum(
                    Series::Start(_)
                    | Series::Column(..)
                    | Series::Difference(..)
                    | Series::PriorMax(..),
                )
                | MatchValue::DistinctCount(
                    Series::Start(_)
                    | Series::Column(..)
                    | Series::Difference(..)
                    | Series::PriorMax(..),
                ) => {}
            }
        }
    }

    /// Populate `self.bufs.eval.child_counts` for `cond` only when `has_child_counts` is raised.
    #[inline]
    pub(super) fn collect_child_counts_for_cond(
        &mut self,
        cond: &'s CompiledCondition,
        bindings: BindingsView<'_, T::Node>,
    ) {
        if !self.bufs.eval.child_counts.is_empty() {
            self.bufs.eval.child_counts.clear();
            if self.bufs.eval.child_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.bufs.eval.child_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if cond.meta.has_child_counts == Flag::Lowered {
            return;
        }
        self.collect_child_counts_expr(&cond.condition.left, bindings);
        self.collect_child_counts_expr(&cond.condition.right, bindings);
    }

    /// Populate `self.bufs.eval.child_counts` with all `ChildCount` subexpression values across `exprs`.
    pub(super) fn collect_child_counts_for(
        &mut self,
        exprs: &[&'s MatchValue],
        bindings: BindingsView<'_, T::Node>,
    ) {
        if !self.bufs.eval.child_counts.is_empty() {
            self.bufs.eval.child_counts.clear();
            if self.bufs.eval.child_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.bufs.eval.child_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        for expr in exprs {
            self.collect_child_counts_expr(expr, bindings);
        }
    }

    /// Evaluate one inner stream or window expression on `row` into a shared `WinScalar`.
    pub(super) fn eval_row_inner(
        &mut self,
        expr: &'s MatchValue,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
        rx_offset: Count,
    ) -> Result<WinScalar, EvalReject> {
        let view = row.bindings.view();
        self.collect_ops_for(&[expr], view);
        self.collect_child_counts_for(&[expr], view);
        let ctx = EvalCtx {
            bindings: view,
            source: self.bufs.source,
            file: self.bufs.file,
            line_starts: &self.bufs.line_starts,
            facts: row.facts.view(),
            ops: &self.bufs.eval.ops,
            anc_counts: &row.anc_counts,
            anc_count_queries: env.anc_count_queries,
            child_counts: &self.bufs.eval.child_counts,
            window: Err(EvalReject::Undefined),
        };
        let mut rx_cursor = rx_offset;
        self.bufs
            .eval
            .cond_scratch
            .eval_scalar_owned(expr, &ctx, expr_regexes, &mut rx_cursor)
    }

    /// Evaluate one pre-collected group-window aggregate task across all `rows`.
    fn eval_group_win_task(
        &mut self,
        task: GroupWinTask<'s>,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
    ) -> Result<WinScalar, EvalReject> {
        match task {
            GroupWinTask::Max {
                series: Series::Value(expr),
                rx_offset,
            } => {
                let mut best = BestWinScalar::Absent;
                for row in rows {
                    let val = self.eval_row_inner(expr, row, env, expr_regexes, rx_offset)?;
                    match &best {
                        BestWinScalar::Absent => best = BestWinScalar::Found(val),
                        BestWinScalar::Found(cur) if val.cmp(cur) == Ordering::Greater => {
                            best = BestWinScalar::Found(val);
                        }
                        BestWinScalar::Found(_) => {}
                    }
                }
                match best {
                    BestWinScalar::Found(val) => Ok(val),
                    BestWinScalar::Absent => Err(EvalReject::Undefined),
                }
            }
            GroupWinTask::Max { series, .. } => window::eval_series(series, rows)?
                .into_iter()
                .max()
                .map(WinScalar::Number)
                .ok_or(EvalReject::Undefined),
            GroupWinTask::Distinct {
                series: Series::Value(expr),
                rx_offset,
            } => {
                self.bufs.eval.distinct_keys.clear();
                if self.bufs.eval.distinct_keys.capacity() > SCRATCH_RETAIN_CAP {
                    self.bufs.eval.distinct_keys.shrink_to(SCRATCH_RETAIN_CAP);
                }
                for row in rows {
                    let val = self.eval_row_inner(expr, row, env, expr_regexes, rx_offset)?;
                    self.bufs.eval.distinct_keys.extend([val]);
                }
                let Ok(num) = i64::try_from(self.bufs.eval.distinct_keys.len()) else {
                    return Err(EvalReject::Undefined);
                };
                Ok(WinScalar::Number(EvalInt(num)))
            }
            GroupWinTask::Distinct { series, .. } => {
                let vals = window::eval_series(series, rows)?;
                self.bufs.eval.distinct_keys.clear();
                if self.bufs.eval.distinct_keys.capacity() > SCRATCH_RETAIN_CAP {
                    self.bufs.eval.distinct_keys.shrink_to(SCRATCH_RETAIN_CAP);
                }
                for item in vals {
                    self.bufs
                        .eval
                        .distinct_keys
                        .extend([WinScalar::Number(item)]);
                }
                let Ok(num) = i64::try_from(self.bufs.eval.distinct_keys.len()) else {
                    return Err(EvalReject::Undefined);
                };
                Ok(WinScalar::Number(EvalInt(num)))
            }
        }
    }

    /// Evaluate all general scalar group-window aggregates for `cond`.
    fn eval_scalar_group_cond(
        &mut self,
        cond: &'s CompiledCondition,
        tasks: &[GroupWinTask<'s>],
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
    ) -> GroupWinResult<'s> {
        self.bufs.eval.win_values.clear();
        if self.bufs.eval.win_values.capacity() > SCRATCH_RETAIN_CAP {
            self.bufs.eval.win_values.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for &task in tasks {
            let val = self.eval_group_win_task(task, rows, env, &cond.expr_regexes);
            self.bufs.eval.win_values.push(val);
        }
        GroupWinResult::Scalars {
            cond,
            values: self.bufs.eval.win_values.drain(..).collect(),
        }
    }

    /// Precompute all group-window aggregates for `clause` across one grouped set of `rows`.
    pub(super) fn compute_group_wins(
        &mut self,
        clause: &'s CompiledClause,
        rows: &[FactRow<T::Node>],
    ) -> Vec<GroupWinResult<'s>> {
        let need_lines = clause.conditions.iter().any(|cond| {
            cond.meta.has_group_win == Flag::Raised && cond.meta.needs_lines == Flag::Raised
        });
        if need_lines {
            extent::populate_lines(self.bufs.source, &mut self.bufs.line_starts);
        }
        let env = StreamEnv {
            anc_count_queries: &clause.anc_count_queries,
        };
        let mut out = Vec::with_capacity(clause.conditions.len());
        let mut collector = GroupWinTaskCollector {
            tasks: Vec::new(),
            rx_cursor: Count(0),
            stack: Vec::new(),
        };
        for cond in &clause.conditions {
            if cond.meta.has_group_win == Flag::Lowered {
                continue;
            }
            let left_win = window::has_group_window_expr(&cond.condition.left) == Flag::Raised;
            let right_win = window::has_group_window_expr(&cond.condition.right) == Flag::Raised;
            if left_win
                && !right_win
                && window::is_classic_int_window(&cond.condition.left) == Flag::Raised
            {
                out.push(GroupWinResult::Int(WindowValue {
                    cond,
                    value: window::eval_win(&cond.condition.left, rows),
                }));
            } else if right_win
                && !left_win
                && window::is_classic_int_window(&cond.condition.right) == Flag::Raised
            {
                out.push(GroupWinResult::Int(WindowValue {
                    cond,
                    value: window::eval_win(&cond.condition.right, rows),
                }));
            } else {
                collector.collect_cond(cond);
                out.push(self.eval_scalar_group_cond(cond, &collector.tasks, rows, env));
            }
        }
        out
    }
}
