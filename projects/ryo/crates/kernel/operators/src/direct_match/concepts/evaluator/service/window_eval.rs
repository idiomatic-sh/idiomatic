//! Tree-backed child-count, operator-span, and group-window evaluation helpers.

use super::super::types::{
    EvalCtx, EvalInt, EvalReject, FactRow, FactView, OpEntry, WinScalar, WindowValue,
};
use super::condition::CondEvalScratch;
use super::window::{GroupWinResult, StreamEnv};
use super::{condition, extent, row_eval, scalars, window};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::DirectBoundNode;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, FileContext, SourceBytes,
};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::cmp::Ordering;

/// High-water retain capacity for reusable stream/window scratch buffers.
const SCRATCH_RETAIN_CAP: usize = 64;

/// Reusable scratch buffers shared across row-level stream and group-window evaluations.
pub(super) struct StreamEvalScratch<'a, N> {
    /// Materialized operator token spans for the active expression.
    pub(super) ops: Vec<OpEntry>,
    /// Unique capture slots needing `MatchProperty::Op` resolution.
    op_slots: Vec<Count>,
    /// Precomputed `ChildCount` values in expression traversal order.
    pub(super) child_counts: Vec<EvalInt>,
    /// Reusable AST child list buffer for `tree.children(...)`.
    children: Vec<N>,
    /// Reusable AST worklist stack for iterative `ChildCount` collection.
    expr_stack: Vec<&'a MatchValue>,
    /// Reusable kind filter set for O(1) `ChildCount` matching.
    kind_set: FxHashSet<KindBits>,
    /// Reusable set for `DistinctCount(Series::Value(..))` aggregation.
    distinct_keys: FxHashSet<WinScalar>,
    /// Reusable staging buffer for one condition's evaluated scalar window aggregates.
    win_values: Vec<Result<WinScalar, EvalReject>>,
    /// Reusable scalar condition-evaluation frame and byte scratch buffers.
    pub(super) cond_scratch: CondEvalScratch<'a>,
}

impl<'a, N> StreamEvalScratch<'a, N> {
    /// Construct empty reusable scratch buffers.
    pub(super) fn new() -> Self {
        Self {
            ops: Vec::new(),
            op_slots: Vec::new(),
            child_counts: Vec::new(),
            children: Vec::new(),
            expr_stack: Vec::new(),
            kind_set: FxHashSet::default(),
            distinct_keys: FxHashSet::default(),
            win_values: Vec::new(),
            cond_scratch: CondEvalScratch::new(),
        }
    }

    /// Populate `self.ops` directly from precomputed `op_slots` without AST traversal (zero alloc).
    #[inline]
    pub(super) fn collect_ops_for_slots<T>(
        &mut self,
        tree: &T,
        op_slots: &[Count],
        bindings: &[BoundSlot<N>],
    ) where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        if !self.ops.is_empty() {
            self.ops.clear();
            if self.ops.capacity() > SCRATCH_RETAIN_CAP {
                self.ops.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if op_slots.is_empty() {
            return;
        }
        for &slot in op_slots {
            if let row_eval::BoundLookup::Found(bound) = row_eval::find_bound(bindings, slot)
                && let DirectBoundNode::Node(node) = bound.node
                && let NodeOperator::Present { span, .. } = tree.operator(node)
            {
                self.ops.push(OpEntry { slot, span });
            }
        }
    }

    /// Populate `self.ops` with operator token spans required by `MatchProperty::Op` reads in `exprs`.
    pub(super) fn collect_ops_for<T>(
        &mut self,
        tree: &T,
        exprs: &[&MatchValue],
        bindings: &[BoundSlot<N>],
    ) where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        self.ops.clear();
        if self.ops.capacity() > SCRATCH_RETAIN_CAP {
            self.ops.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.op_slots.clear();
        if self.op_slots.capacity() > SCRATCH_RETAIN_CAP {
            self.op_slots.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for expr in exprs {
            condition::collect_op_slots(expr, &mut self.op_slots);
        }
        for &slot in &self.op_slots {
            if let row_eval::BoundLookup::Found(bound) = row_eval::find_bound(bindings, slot)
                && let DirectBoundNode::Node(node) = bound.node
                && let NodeOperator::Present { span, .. } = tree.operator(node)
            {
                self.ops.push(OpEntry { slot, span });
            }
        }
    }

    /// Count direct children of `node` whose AST kind is in `kinds` using O(1) `self.kind_set` probes.
    fn count_matching_children<T>(&mut self, tree: &T, node: N, kinds: &[KindBits]) -> usize
    where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        self.children.clear();
        if self.children.capacity() > SCRATCH_RETAIN_CAP {
            self.children.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.kind_set.clear();
        if self.kind_set.capacity() > SCRATCH_RETAIN_CAP {
            self.kind_set.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.kind_set.extend(kinds.iter().copied());
        tree.children(node, &mut self.children);
        let mut matched = 0_usize;
        for &child in &self.children {
            if self.kind_set.contains(&tree.node(child).kind) {
                matched += 1;
            }
        }
        matched
    }

    /// Iteratively collect `ChildCount` values for one `expr` in expression traversal order.
    fn collect_child_counts_expr<T>(
        &mut self,
        tree: &T,
        expr: &'a MatchValue,
        bindings: &[BoundSlot<N>],
    ) where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        self.expr_stack.clear();
        if self.expr_stack.capacity() > SCRATCH_RETAIN_CAP {
            self.expr_stack.shrink_to(SCRATCH_RETAIN_CAP);
        }
        self.expr_stack.push(expr);
        while let Some(cur) = self.expr_stack.pop() {
            match cur {
                MatchValue::ChildCount(slot, kinds) => {
                    let count = match row_eval::find_bound(bindings, *slot) {
                        row_eval::BoundLookup::Found(bound) => match bound.node {
                            DirectBoundNode::Node(node) => {
                                self.count_matching_children(tree, node, kinds)
                            }
                            DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => 0,
                        },
                        row_eval::BoundLookup::Absent => 0,
                    };
                    self.child_counts
                        .push(EvalInt(i64::try_from(count).unwrap_or(i64::MAX)));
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
                | MatchValue::CountInFile(inner) => self.expr_stack.push(inner),
                MatchValue::Tuple(items) => self.expr_stack.extend(items.iter().rev()),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    self.expr_stack.push(rhs);
                    self.expr_stack.push(lhs);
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

    /// Populate `self.child_counts` for `cond` only when `cond.meta.has_child_counts` is raised (O(1) fast path).
    #[inline]
    pub(super) fn collect_child_counts_for_cond<T>(
        &mut self,
        tree: &T,
        cond: &'a CompiledCondition,
        bindings: &[BoundSlot<N>],
    ) where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        if !self.child_counts.is_empty() {
            self.child_counts.clear();
            if self.child_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.child_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        if cond.meta.has_child_counts == Flag::Lowered {
            return;
        }
        self.collect_child_counts_expr(tree, &cond.condition.left, bindings);
        self.collect_child_counts_expr(tree, &cond.condition.right, bindings);
    }

    /// Populate `self.child_counts` with all `ChildCount` subexpression values across `exprs`.
    pub(super) fn collect_child_counts_for<T>(
        &mut self,
        tree: &T,
        exprs: &[&'a MatchValue],
        bindings: &[BoundSlot<N>],
    ) where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        if !self.child_counts.is_empty() {
            self.child_counts.clear();
            if self.child_counts.capacity() > SCRATCH_RETAIN_CAP {
                self.child_counts.shrink_to(SCRATCH_RETAIN_CAP);
            }
        }
        for expr in exprs {
            self.collect_child_counts_expr(tree, expr, bindings);
        }
    }

    /// Evaluate one inner stream or window expression on `row` into a shared `WinScalar`.
    pub(super) fn eval_row_inner<T>(
        &mut self,
        tree: &T,
        expr: &'a MatchValue,
        row: &FactRow<N>,
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
        rx_offset: Count,
    ) -> Result<WinScalar, EvalReject>
    where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        self.collect_ops_for(tree, &[expr], &row.bindings);
        self.collect_child_counts_for(tree, &[expr], &row.bindings);
        let ctx = EvalCtx {
            bindings: &row.bindings,
            source: env.src,
            file: env.file,
            line_starts: env.starts,
            facts: FactView::Shared(&row.facts),
            ops: &self.ops,
            anc_counts: &row.anc_counts,
            anc_count_queries: env.anc_count_queries,
            child_counts: &self.child_counts,
            window: Err(EvalReject::Undefined),
        };
        let mut rx_cursor = rx_offset;
        condition::eval_scalar_owned(
            expr,
            &ctx,
            expr_regexes,
            &mut rx_cursor,
            &mut self.cond_scratch,
        )
    }

    /// Evaluate one pre-collected group-window aggregate task across all `rows`.
    fn eval_group_win_task<T>(
        &mut self,
        tree: &T,
        task: GroupWinTask<'a>,
        rows: &[FactRow<N>],
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
    ) -> Result<WinScalar, EvalReject>
    where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        match task {
            GroupWinTask::Max {
                series: Series::Value(expr),
                rx_offset,
            } => {
                let mut best: Option<WinScalar> = None;
                for row in rows {
                    let val = self.eval_row_inner(tree, expr, row, env, expr_regexes, rx_offset)?;
                    let replace = match &best {
                        None => true,
                        Some(cur) => val.cmp(cur) == Ordering::Greater,
                    };
                    if replace {
                        best = Some(val);
                    }
                }
                best.ok_or(EvalReject::Undefined)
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
                self.distinct_keys.clear();
                if self.distinct_keys.capacity() > SCRATCH_RETAIN_CAP {
                    self.distinct_keys.shrink_to(SCRATCH_RETAIN_CAP);
                }
                for row in rows {
                    let val = self.eval_row_inner(tree, expr, row, env, expr_regexes, rx_offset)?;
                    self.distinct_keys.extend([val]);
                }
                let Ok(num) = i64::try_from(self.distinct_keys.len()) else {
                    return Err(EvalReject::Undefined);
                };
                Ok(WinScalar::Number(EvalInt(num)))
            }
            GroupWinTask::Distinct { series, .. } => {
                let vals = window::eval_series(series, rows)?;
                self.distinct_keys.clear();
                if self.distinct_keys.capacity() > SCRATCH_RETAIN_CAP {
                    self.distinct_keys.shrink_to(SCRATCH_RETAIN_CAP);
                }
                for item in vals {
                    self.distinct_keys.extend([WinScalar::Number(item)]);
                }
                let Ok(num) = i64::try_from(self.distinct_keys.len()) else {
                    return Err(EvalReject::Undefined);
                };
                Ok(WinScalar::Number(EvalInt(num)))
            }
        }
    }

    /// Evaluate all general scalar group-window aggregates for `cond` using reusable `self.win_values`.
    fn eval_scalar_group_cond<T>(
        &mut self,
        tree: &T,
        cond: &'a CompiledCondition,
        tasks: &[GroupWinTask<'a>],
        rows: &[FactRow<N>],
        env: StreamEnv<'_>,
    ) -> GroupWinResult<'a>
    where
        T: SyntaxTreeServicePort<Node = N>,
        N: Copy,
    {
        self.win_values.clear();
        if self.win_values.capacity() > SCRATCH_RETAIN_CAP {
            self.win_values.shrink_to(SCRATCH_RETAIN_CAP);
        }
        for &task in tasks {
            let val = self.eval_group_win_task(tree, task, rows, env, &cond.expr_regexes);
            self.win_values.push(val);
        }
        GroupWinResult::Scalars {
            cond,
            values: self.win_values.drain(..).collect(),
        }
    }
}

/// One group-window aggregate extracted from a condition expression before evaluation.
#[derive(Clone, Copy)]
enum GroupWinTask<'a> {
    /// `Maximum(series)` starting at inline regex offset `rx_offset`.
    Max {
        /// Underlying series definition.
        series: &'a Series,
        /// Regex cursor offset at the start of this aggregate.
        rx_offset: Count,
    },
    /// `DistinctCount(series)` starting at inline regex offset `rx_offset`.
    Distinct {
        /// Underlying series definition.
        series: &'a Series,
        /// Regex cursor offset at the start of this aggregate.
        rx_offset: Count,
    },
}

/// Pure AST worklist collecting group-window tasks from both sides of a condition.
struct GroupWinTaskCollector<'a> {
    /// Accumulated tasks in exact expression traversal order.
    tasks: Vec<GroupWinTask<'a>>,
    /// Running inline regex cursor.
    rx_cursor: Count,
    /// Reusable AST traversal stack.
    stack: Vec<&'a MatchValue>,
}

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

/// Precompute all group-window aggregates for `clause` across one grouped set of `rows`.
pub(super) fn compute_group_wins<'a, T>(
    tree: &T,
    clause: &'a CompiledClause,
    rows: &[FactRow<T::Node>],
    file: FileContext<'_>,
    src: SourceBytes<'_>,
    line_starts: &mut Vec<Count>,
    scratch: &mut StreamEvalScratch<'a, T::Node>,
) -> Vec<GroupWinResult<'a>>
where
    T: SyntaxTreeServicePort,
{
    let need_lines = clause.conditions.iter().any(|cond| {
        cond.meta.has_group_win == Flag::Raised && cond.meta.needs_lines == Flag::Raised
    });
    let starts = if need_lines {
        extent::ensure_lines(src, line_starts)
    } else {
        &[][..]
    };
    let env = StreamEnv {
        file,
        src,
        starts,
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
            out.push(scratch.eval_scalar_group_cond(tree, cond, &collector.tasks, rows, env));
        }
    }
    out
}
