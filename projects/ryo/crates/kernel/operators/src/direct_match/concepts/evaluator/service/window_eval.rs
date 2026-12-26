//! Tree-backed child-count, group-window, and file-preorder stream methods on `EvaluatorReader`.

use super::super::types::{EvalCtx, EvalInt, EvalReject, FactRow, OpEntry, Scalar, WindowValue};
use super::window::{CondSlotRange, GroupWinResult, StreamEnv, StreamKey, StreamSlotState};
use super::{EvaluatorReader, condition, extent, scalars, window};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, DirectBoundNode, FileContext, SourceBytes,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchValue, Series};
use std::mem;

impl<Owner, T: SyntaxTreeServicePort> EvaluatorReader<'_, Owner, T> {
    fn collect_child_counts_expr(
        &self,
        expr: &MatchValue,
        bindings: &[BoundSlot<T::Node>],
        kids: &mut Vec<T::Node>,
        out: &mut Vec<EvalInt>,
    ) {
        match expr {
            MatchValue::ChildCount(slot, kinds) => {
                let count = match bindings.iter().find(|s| s.slot == *slot).map(|s| s.node) {
                    Some(DirectBoundNode::Node(n)) => {
                        kids.clear();
                        self.tree.children(n, kids);
                        kids.iter()
                            .filter(|&&c| kinds.contains(&self.tree.node(c).kind))
                            .count()
                    }
                    _ => 0,
                };
                out.push(EvalInt(i64::try_from(count).unwrap_or(i64::MAX)));
            }
            MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
                self.collect_child_counts_expr(i, bindings, kids, out);
            }
            MatchValue::StripPrefix(i, _)
            | MatchValue::StripSuffix(i, _)
            | MatchValue::Lower(i)
            | MatchValue::NaturalKey(i)
            | MatchValue::CharLen(i)
            | MatchValue::CountMatches(i, _)
            | MatchValue::DistinctMatches(i, _)
            | MatchValue::FirstInFile(i)
            | MatchValue::PrevInFile(i)
            | MatchValue::PriorCountInFile(i)
            | MatchValue::CountInFile(i) => self.collect_child_counts_expr(i, bindings, kids, out),
            MatchValue::Tuple(items) => {
                for it in items {
                    self.collect_child_counts_expr(it, bindings, kids, out);
                }
            }
            MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
                self.collect_child_counts_expr(a, bindings, kids, out);
                self.collect_child_counts_expr(b, bindings, kids, out);
            }
            _ => {}
        }
    }

    pub(super) fn collect_child_counts_for(
        &self,
        exprs: &[&MatchValue],
        bindings: &[BoundSlot<T::Node>],
        out: &mut Vec<EvalInt>,
    ) {
        out.clear();
        if exprs.iter().all(|e| scalars::count_child_counts(e).0 == 0) {
            return;
        }
        let mut kids = Vec::new();
        for expr in exprs {
            self.collect_child_counts_expr(expr, bindings, &mut kids, out);
        }
    }

    fn collect_ops_for(
        &self,
        exprs: &[&MatchValue],
        bindings: &[BoundSlot<T::Node>],
        out: &mut Vec<OpEntry>,
    ) {
        out.clear();
        let mut slots = Vec::new();
        for expr in exprs {
            condition::collect_op_slots(expr, &mut slots);
        }
        for slot in slots {
            if let Some(b) = bindings.iter().find(|s| s.slot == slot)
                && let DirectBoundNode::Node(n) = b.node
                && let NodeOperator::Present { span, .. } = self.tree.operator(n)
            {
                out.push(OpEntry { slot, span });
            }
        }
    }

    fn eval_row_inner(
        &self,
        expr: &MatchValue,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
        rx_offset: Count,
        ops: &mut Vec<OpEntry>,
    ) -> Result<Scalar<'static>, EvalReject> {
        self.collect_ops_for(&[expr], &row.bindings, ops);
        let mut child_counts = Vec::new();
        self.collect_child_counts_for(&[expr], &row.bindings, &mut child_counts);
        let ctx = EvalCtx {
            bindings: &row.bindings,
            source: env.src,
            file: env.file,
            line_starts: env.starts,
            facts: &row.facts,
            ops,
            anc_kinds: &row.anc_kinds,
            child_counts: &child_counts,
            window: Err(EvalReject::Undefined),
        };
        let mut rx = rx_offset;
        condition::eval_scalar_owned(expr, &ctx, expr_regexes, &mut rx)
    }

    fn eval_series_scalar(
        &self,
        s: &Series,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
        rx_offset: Count,
    ) -> Result<Vec<Scalar<'static>>, EvalReject> {
        match s {
            Series::Value(expr) => {
                let mut ops = Vec::new();
                let mut out = Vec::with_capacity(rows.len());
                for row in rows {
                    out.push(self.eval_row_inner(expr, row, env, expr_regexes, rx_offset, &mut ops)?);
                }
                Ok(out)
            }
            Series::Start(_) | Series::Column(..) | Series::Difference(..) | Series::PriorMax(..) => {
                Ok(window::eval_series(s, rows)?.into_iter().map(Scalar::Number).collect())
            }
        }
    }

    fn collect_group_win_scalars(
        &self,
        expr: &MatchValue,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        expr_regexes: &[CompiledRegex],
        rx_cursor: &mut Count,
        out: &mut Vec<Result<Scalar<'static>, EvalReject>>,
    ) {
        match expr {
            MatchValue::Maximum(s) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(expr).0;
                let val = self
                    .eval_series_scalar(s, rows, env, expr_regexes, rx_offset)
                    .and_then(|vals| vals.into_iter().max().ok_or(EvalReject::Undefined));
                out.push(val);
            }
            MatchValue::DistinctCount(s) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(expr).0;
                let val = self.eval_series_scalar(s, rows, env, expr_regexes, rx_offset).and_then(|vals| {
                    let mut set = FxHashSet::default();
                    for item in vals {
                        set.extend([window::scalar_to_stream_key(item)?]);
                    }
                    let n = i64::try_from(set.len()).map_err(|_| EvalReject::Undefined)?;
                    Ok(Scalar::Number(EvalInt(n)))
                });
                out.push(val);
            }
            MatchValue::CountMatches(i, _) | MatchValue::DistinctMatches(i, _) => {
                rx_cursor.0 += 1;
                self.collect_group_win_scalars(i, rows, env, expr_regexes, rx_cursor, out);
            }
            MatchValue::Tuple(items) => {
                for it in items {
                    self.collect_group_win_scalars(it, rows, env, expr_regexes, rx_cursor, out);
                }
            }
            MatchValue::StripPrefix(i, _)
            | MatchValue::StripSuffix(i, _)
            | MatchValue::Lower(i)
            | MatchValue::NaturalKey(i)
            | MatchValue::CharLen(i) => {
                self.collect_group_win_scalars(i, rows, env, expr_regexes, rx_cursor, out);
            }
            MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
                self.collect_group_win_scalars(a, rows, env, expr_regexes, rx_cursor, out);
                self.collect_group_win_scalars(b, rows, env, expr_regexes, rx_cursor, out);
            }
            _ => {}
        }
    }

    pub(super) fn compute_group_wins<'a>(
        &self,
        clause: &'a CompiledClause,
        rows: &[FactRow<T::Node>],
        file: FileContext<'_>,
        src: SourceBytes<'_>,
        line_starts: &mut Vec<Count>,
    ) -> Vec<GroupWinResult<'a>> {
        let need_lines = clause.conditions.iter().any(|c| {
            window::cond_has_group_win(c) == Flag::Raised
                && (condition::needs_line_index(&c.condition.left) == Flag::Raised
                    || condition::needs_line_index(&c.condition.right) == Flag::Raised)
        });
        let starts = if need_lines { extent::ensure_lines(src, line_starts) } else { &[][..] };
        let env = StreamEnv { file, src, starts };
        let mut out = Vec::new();
        for c in &clause.conditions {
            let lw = window::has_group_window_expr(&c.condition.left) == Flag::Raised;
            let rw = window::has_group_window_expr(&c.condition.right) == Flag::Raised;
            if !lw && !rw {
                continue;
            }
            if lw && !rw && window::is_classic_int_window(&c.condition.left) == Flag::Raised {
                out.push(GroupWinResult::Int(WindowValue { cond: c, value: window::eval_win(&c.condition.left, rows) }));
            } else if rw && !lw && window::is_classic_int_window(&c.condition.right) == Flag::Raised {
                out.push(GroupWinResult::Int(WindowValue { cond: c, value: window::eval_win(&c.condition.right, rows) }));
            } else {
                let mut values = Vec::new();
                let mut rx_cursor = Count(0);
                self.collect_group_win_scalars(&c.condition.left, rows, env, &c.expr_regexes, &mut rx_cursor, &mut values);
                self.collect_group_win_scalars(&c.condition.right, rows, env, &c.expr_regexes, &mut rx_cursor, &mut values);
                out.push(GroupWinResult::Scalars { cond: c, values });
            }
        }
        out
    }

    fn collect_stream_slots<'a>(
        &self,
        expr: &'a MatchValue,
        expr_regexes: &'a [CompiledRegex],
        rx_cursor: &mut Count,
        rows: &[FactRow<T::Node>],
        env: StreamEnv<'_>,
        out: &mut Vec<StreamSlotState<'a>>,
    ) {
        match expr {
            MatchValue::FirstInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                let mut ops = Vec::new();
                let value = match rows.first() {
                    Some(first) => self.eval_row_inner(inner, first, env, expr_regexes, rx_offset, &mut ops),
                    None => Err(EvalReject::Undefined),
                };
                out.push(StreamSlotState::First { value });
            }
            MatchValue::PrevInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                out.push(StreamSlotState::Prev { inner, expr_regexes, rx_offset, prev: Err(EvalReject::Undefined) });
            }
            MatchValue::PriorCountInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                out.push(StreamSlotState::PriorCount { inner, expr_regexes, rx_offset, seen: FxHashMap::default() });
            }
            MatchValue::CountInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                let mut totals: FxHashMap<StreamKey, EvalInt> = FxHashMap::default();
                let mut ops = Vec::new();
                for row in rows {
                    if let Ok(val) = self.eval_row_inner(inner, row, env, expr_regexes, rx_offset, &mut ops)
                        && let Ok(key) = window::scalar_to_stream_key(val)
                    {
                        let entry = totals.entry(key).or_insert(EvalInt(0));
                        entry.0 += 1;
                    }
                }
                out.push(StreamSlotState::TotalCount { inner, expr_regexes, rx_offset, totals });
            }
            MatchValue::CountMatches(i, _) | MatchValue::DistinctMatches(i, _) => {
                rx_cursor.0 += 1;
                self.collect_stream_slots(i, expr_regexes, rx_cursor, rows, env, out);
            }
            MatchValue::Tuple(items) => {
                for it in items {
                    self.collect_stream_slots(it, expr_regexes, rx_cursor, rows, env, out);
                }
            }
            MatchValue::StripPrefix(i, _)
            | MatchValue::StripSuffix(i, _)
            | MatchValue::Lower(i)
            | MatchValue::NaturalKey(i)
            | MatchValue::CharLen(i) => {
                self.collect_stream_slots(i, expr_regexes, rx_cursor, rows, env, out);
            }
            MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
                self.collect_stream_slots(a, expr_regexes, rx_cursor, rows, env, out);
                self.collect_stream_slots(b, expr_regexes, rx_cursor, rows, env, out);
            }
            _ => {}
        }
    }

    fn step_stream_slot(
        &self,
        slot: &mut StreamSlotState<'_>,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
        ops: &mut Vec<OpEntry>,
    ) -> Result<Scalar<'static>, EvalReject> {
        match slot {
            StreamSlotState::First { value } => value.clone(),
            StreamSlotState::Prev { inner, expr_regexes, rx_offset, prev } => {
                let cur = self.eval_row_inner(inner, row, env, expr_regexes, *rx_offset, ops);
                mem::replace(prev, cur)
            }
            StreamSlotState::PriorCount { inner, expr_regexes, rx_offset, seen } => {
                let val = self.eval_row_inner(inner, row, env, expr_regexes, *rx_offset, ops)?;
                let key = window::scalar_to_stream_key(val)?;
                let entry = seen.entry(key).or_insert(EvalInt(0));
                let prior = *entry;
                entry.0 += 1;
                Ok(Scalar::Number(prior))
            }
            StreamSlotState::TotalCount { inner, expr_regexes, rx_offset, totals } => {
                let val = self.eval_row_inner(inner, row, env, expr_regexes, *rx_offset, ops)?;
                let key = window::scalar_to_stream_key(val)?;
                let total = match totals.get(&key) {
                    Some(&c) => c,
                    None => EvalInt(0),
                };
                Ok(Scalar::Number(total))
            }
        }
    }

    fn eval_stream_cond(
        &self,
        cond: &CompiledCondition,
        range: CondSlotRange,
        row: &FactRow<T::Node>,
        env: StreamEnv<'_>,
        row_vals: &[Result<Scalar<'static>, EvalReject>],
        ops: &mut Vec<OpEntry>,
    ) -> Flag {
        self.collect_ops_for(&[&cond.condition.left, &cond.condition.right], &row.bindings, ops);
        let mut child_counts = Vec::new();
        self.collect_child_counts_for(
            &[&cond.condition.left, &cond.condition.right],
            &row.bindings,
            &mut child_counts,
        );
        let ctx = EvalCtx {
            bindings: &row.bindings,
            source: env.src,
            file: env.file,
            line_starts: env.starts,
            facts: &row.facts,
            ops,
            anc_kinds: &row.anc_kinds,
            child_counts: &child_counts,
            window: Err(EvalReject::Undefined),
        };
        if condition::eval_cond_with_windows(cond, &ctx, &row_vals[range.start.0..range.end.0]).is_ok() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    pub(super) fn filter_file_stream_rows(
        &self,
        clause: &CompiledClause,
        mut rows: Vec<FactRow<T::Node>>,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
        line_starts: &mut Vec<Count>,
    ) -> Vec<FactRow<T::Node>> {
        if rows.is_empty() {
            return rows;
        }
        if !rows.windows(2).all(|w| window::row_preorder_key(&w[0]) <= window::row_preorder_key(&w[1])) {
            rows.sort_by_key(window::row_preorder_key);
        }
        let cond_needs_lines = |c: &CompiledCondition| {
            condition::needs_line_index(&c.condition.left) == Flag::Raised
                || condition::needs_line_index(&c.condition.right) == Flag::Raised
        };
        let need_lines = clause.conditions.iter().any(|c| window::cond_has_file_stream(c) == Flag::Raised && cond_needs_lines(c))
            || clause.or_groups.iter().any(|og| {
                window::or_group_has_file_stream(og) == Flag::Raised
                    && og.0.iter().any(|br| br.iter().any(cond_needs_lines))
            });
        let starts = if need_lines { extent::ensure_lines(src, line_starts) } else { &[][..] };
        let env = StreamEnv { file, src, starts };

        let mut slots: Vec<StreamSlotState<'_>> = Vec::new();
        let mut cond_ranges: Vec<(&CompiledCondition, CondSlotRange)> = Vec::new();
        for c in &clause.conditions {
            if window::cond_has_file_stream(c) == Flag::Raised && window::cond_has_group_win(c) == Flag::Lowered {
                let start = Count(slots.len());
                let mut rx_cursor = Count(0);
                self.collect_stream_slots(&c.condition.left, &c.expr_regexes, &mut rx_cursor, &rows, env, &mut slots);
                self.collect_stream_slots(&c.condition.right, &c.expr_regexes, &mut rx_cursor, &rows, env, &mut slots);
                cond_ranges.push((c, CondSlotRange { start, end: Count(slots.len()) }));
            }
        }
        let mut og_ranges: Vec<Vec<Vec<(&CompiledCondition, CondSlotRange)>>> = Vec::new();
        for og in &clause.or_groups {
            if window::or_group_has_file_stream(og) == Flag::Lowered {
                continue;
            }
            let mut br_list = Vec::with_capacity(og.0.len());
            for br in &og.0 {
                let mut c_list = Vec::with_capacity(br.len());
                for c in br {
                    let start = Count(slots.len());
                    let mut rx_cursor = Count(0);
                    self.collect_stream_slots(&c.condition.left, &c.expr_regexes, &mut rx_cursor, &rows, env, &mut slots);
                    self.collect_stream_slots(&c.condition.right, &c.expr_regexes, &mut rx_cursor, &rows, env, &mut slots);
                    c_list.push((c, CondSlotRange { start, end: Count(slots.len()) }));
                }
                br_list.push(c_list);
            }
            og_ranges.push(br_list);
        }
        let mut kept = Vec::with_capacity(rows.len());
        let mut row_vals: Vec<Result<Scalar<'static>, EvalReject>> = Vec::with_capacity(slots.len());
        let mut ops = Vec::new();
        for row in rows {
            row_vals.clear();
            for slot in &mut slots {
                row_vals.push(self.step_stream_slot(slot, &row, env, &mut ops));
            }
            let conds_ok = cond_ranges
                .iter()
                .all(|&(c, r)| self.eval_stream_cond(c, r, &row, env, &row_vals, &mut ops) == Flag::Raised);
            let ogs_ok = conds_ok
                && og_ranges.iter().all(|og| {
                    og.iter().any(|br| {
                        br.iter().all(|&(c, r)| {
                            self.eval_stream_cond(c, r, &row, env, &row_vals, &mut ops) == Flag::Raised
                        })
                    })
                });
            if ogs_ok {
                kept.push(row);
            }
        }
        kept
    }
}
