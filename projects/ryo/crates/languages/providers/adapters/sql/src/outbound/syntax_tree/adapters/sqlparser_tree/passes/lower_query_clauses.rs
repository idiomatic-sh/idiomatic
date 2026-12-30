//! Iterative SQL `WHERE`, `HAVING`, `GROUP BY`, `ORDER BY`, and `LIMIT` / `OFFSET` clause steps.

use super::super::constants::{
    KW_ASC, KW_DESC, KW_FIRST, KW_GROUP, KW_HAVING, KW_LAST, KW_LIMIT, KW_NULLS, KW_OFFSET,
    KW_ORDER, KW_USING, KW_WHERE, SET_EXCEPT, SET_EXCEPT_ALL, SET_EXCEPT_DISTINCT, SET_INTERSECT,
    SET_INTERSECT_ALL, SET_INTERSECT_DISTINCT, SET_UNION, SET_UNION_ALL, SET_UNION_DISTINCT,
};
use super::super::types::{
    DecodedRange, LowerError, SpanLookup, SqlLabel, SqlNode, StackCount, TokenLookback,
};
use super::builder::SqlLowerCtx;
use super::lower_state::{ClauseStep, ExprStep, LowerStep, Lowerer};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use sqlparser::ast::{
    GroupByExpr, LimitClause, OrderBy, OrderByExpr, OrderByKind, OrderBySort, SetOperator,
    SetQuantifier,
};

/// Canonical pure SQL set-operation label combining operator and quantifier.
pub(super) const fn set_operation_label(op: SetOperator, quantifier: SetQuantifier) -> SqlLabel {
    match (op, quantifier) {
        (SetOperator::Union, SetQuantifier::All | SetQuantifier::AllByName) => {
            SqlLabel(SET_UNION_ALL)
        }
        (SetOperator::Union, SetQuantifier::Distinct | SetQuantifier::DistinctByName) => {
            SqlLabel(SET_UNION_DISTINCT)
        }
        (SetOperator::Union, SetQuantifier::None | SetQuantifier::ByName) => SqlLabel(SET_UNION),
        (SetOperator::Intersect, SetQuantifier::All | SetQuantifier::AllByName) => {
            SqlLabel(SET_INTERSECT_ALL)
        }
        (SetOperator::Intersect, SetQuantifier::Distinct | SetQuantifier::DistinctByName) => {
            SqlLabel(SET_INTERSECT_DISTINCT)
        }
        (SetOperator::Intersect, SetQuantifier::None | SetQuantifier::ByName) => {
            SqlLabel(SET_INTERSECT)
        }
        (
            SetOperator::Except | SetOperator::Minus,
            SetQuantifier::All | SetQuantifier::AllByName,
        ) => SqlLabel(SET_EXCEPT_ALL),
        (
            SetOperator::Except | SetOperator::Minus,
            SetQuantifier::Distinct | SetQuantifier::DistinctByName,
        ) => SqlLabel(SET_EXCEPT_DISTINCT),
        (SetOperator::Except | SetOperator::Minus, SetQuantifier::None | SetQuantifier::ByName) => {
            SqlLabel(SET_EXCEPT)
        }
    }
}

/// Execute one iterative clause-lowering step on `lo.driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_clause<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    step: ClauseStep<'a>,
) -> Result<(), LowerError> {
    match step {
        ClauseStep::FinishWhere => finish_where(lo)?,
        ClauseStep::FinishHaving => finish_having(lo)?,
        ClauseStep::EnterGroupBy(group_by) => enter_group_by(lo, group_by),
        ClauseStep::FinishGroupBy { count } => finish_group_by(lo, count)?,
        ClauseStep::EnterOrderBy(order_by) => enter_order_by(lo, order_by),
        ClauseStep::EnterOrderByList(exprs) => enter_order_by_list(lo, exprs),
        ClauseStep::FinishOrderByItem(item) => finish_order_by_item(lo, item)?,
        ClauseStep::FinishOrderByList { count } => finish_order_by_list(lo, count)?,
        ClauseStep::EnterLimit(clause) => enter_limit(lo, clause),
        ClauseStep::AttachLimitExpr { parent } => attach_limit_expr(lo, parent)?,
        ClauseStep::FinishOffsetClause => finish_offset_clause(lo)?,
        ClauseStep::FinishOffsetCommaLimit { node } => finish_offset_comma_limit(lo, node)?,
    }
    Ok(())
}

/// Finalize a `WHERE <expr>` clause from its lowered condition on `results`.
pub(super) fn finish_where(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    let cond = lo.driver.pop_node()?;
    let cond_span = lo.ctx.node_span(cond);
    let where_span = match lo
        .ctx
        .find_prev_keyword(cond_span.start, SqlLabel(KW_WHERE))
    {
        SpanLookup::Found(kw_span) => SqlLowerCtx::union_spans(kw_span, cond_span),
        SpanLookup::Absent => cond_span,
    };
    let node = lo.ctx.alloc_node(
        Node::WhereClause,
        Role::Where,
        where_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, cond);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize a `HAVING <expr>` clause from its lowered condition on `results`.
pub(super) fn finish_having(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    let cond = lo.driver.pop_node()?;
    let cond_span = lo.ctx.node_span(cond);
    let having_span = match lo
        .ctx
        .find_prev_keyword(cond_span.start, SqlLabel(KW_HAVING))
    {
        SpanLookup::Found(kw_span) => SqlLowerCtx::union_spans(kw_span, cond_span),
        SpanLookup::Absent => cond_span,
    };
    let node = lo.ctx.alloc_node(
        Node::HavingClause,
        Role::Having,
        having_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, cond);
    lo.driver.push_node(node);
    Ok(())
}

/// Schedule lowering of a `GROUP BY` clause onto `lo.driver`.
pub(super) fn enter_group_by<'a>(lo: &mut Lowerer<'a, '_, '_>, group_by: &'a GroupByExpr) {
    match group_by {
        GroupByExpr::All(_) => {
            let span = ByteSpan {
                start: lo.ctx.bom,
                end: lo.ctx.bom,
            };
            lo.driver.push_node(lo.ctx.alloc_node(
                Node::GroupByClause,
                Role::GroupBy,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            ));
        }
        GroupByExpr::Expressions(exprs, _) => {
            lo.driver
                .push_step(LowerStep::Clause(ClauseStep::FinishGroupBy {
                    count: StackCount(exprs.len()),
                }));
            for expr in exprs.iter().rev() {
                lo.driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
            }
        }
    }
}

/// Allocate `Node::GroupByClause` from `count` lowered grouping expressions on `results`.
pub(super) fn finish_group_by(
    lo: &mut Lowerer<'_, '_, '_>,
    count: StackCount,
) -> Result<(), LowerError> {
    let base = lo.driver.checked_base(count)?;
    let mut span = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    if let Some(children) = lo.driver.results.get(base.0..) {
        for &child in children {
            span = SqlLowerCtx::union_spans(span, lo.ctx.node_span(child));
        }
    }
    if let SpanLookup::Found(group_kw) =
        lo.ctx
            .scan_prev_keyword(span.start, SqlLabel(KW_GROUP), TokenLookback(3_usize))
    {
        span = SqlLowerCtx::union_spans(group_kw, span);
    }
    let node = lo.ctx.alloc_node(
        Node::GroupByClause,
        Role::GroupBy,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    if let Some(children) = lo.driver.results.get(base.0..) {
        for &child in children {
            lo.ctx.attach_child(node, child);
        }
    }
    lo.driver.truncate_results(base);
    lo.driver.push_node(node);
    Ok(())
}

/// Schedule lowering of an `ORDER BY` clause onto `lo.driver`.
pub(super) fn enter_order_by<'a>(lo: &mut Lowerer<'a, '_, '_>, order_by: &'a OrderBy) {
    match &order_by.kind {
        OrderByKind::Expressions(exprs) => enter_order_by_list(lo, exprs),
        OrderByKind::All(_) => {
            let span = ByteSpan {
                start: lo.ctx.bom,
                end: lo.ctx.bom,
            };
            lo.driver.push_node(lo.ctx.alloc_node(
                Node::OrderByClause,
                Role::OrderBy,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            ));
        }
    }
}

/// Schedule lowering of an `OrderByExpr` list onto `lo.driver`.
pub(super) fn enter_order_by_list<'a>(lo: &mut Lowerer<'a, '_, '_>, exprs: &'a [OrderByExpr]) {
    lo.driver
        .push_step(LowerStep::Clause(ClauseStep::FinishOrderByList {
            count: StackCount(exprs.len()),
        }));
    for item in exprs.iter().rev() {
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::FinishOrderByItem(item)));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &item.expr,
            Role::Operand,
        )));
    }
}

/// Finalize a single `OrderByItem` (`expr [ASC|DESC] [NULLS FIRST|LAST]`) from its operand on `results`.
pub(super) fn finish_order_by_item(
    lo: &mut Lowerer<'_, '_, '_>,
    item: &OrderByExpr,
) -> Result<(), LowerError> {
    let expr_node = lo.driver.pop_node()?;
    let mut span = lo.ctx.node_span(expr_node);
    let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
    let idx = lo
        .ctx
        .storage
        .lexemes
        .partition_point(|lex| lex.span.start < span.end);
    if let Some(tail) = lo.ctx.storage.lexemes.get(idx..) {
        for lex in tail {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind == kw_kind {
                let text = lo.ctx.raw_text(lex.span).0;
                if text.eq_ignore_ascii_case(KW_ASC)
                    || text.eq_ignore_ascii_case(KW_DESC)
                    || text.eq_ignore_ascii_case(KW_NULLS)
                    || text.eq_ignore_ascii_case(KW_FIRST)
                    || text.eq_ignore_ascii_case(KW_LAST)
                {
                    span = SqlLowerCtx::union_spans(span, lex.span);
                    continue;
                }
            }
            break;
        }
    }
    let dir_name = match &item.options.sort {
        Some(OrderBySort::Asc) => lo.ctx.intern_label(SqlLabel(KW_ASC)),
        Some(OrderBySort::Desc) => lo.ctx.intern_label(SqlLabel(KW_DESC)),
        Some(OrderBySort::Using(_)) => lo.ctx.intern_label(SqlLabel(KW_USING)),
        None => DecodedRange::Absent,
    };
    let node = lo.ctx.alloc_node(
        Node::OrderByItem,
        Role::None,
        span,
        NodeOperator::Absent,
        dir_name,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, expr_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Allocate `Node::OrderByClause` from `count` lowered `OrderByItem` nodes on `results`.
pub(super) fn finish_order_by_list(
    lo: &mut Lowerer<'_, '_, '_>,
    count: StackCount,
) -> Result<(), LowerError> {
    let base = lo.driver.checked_base(count)?;
    let mut span = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    if let Some(items) = lo.driver.results.get(base.0..) {
        for &item_node in items {
            span = SqlLowerCtx::union_spans(span, lo.ctx.node_span(item_node));
        }
    }
    if let SpanLookup::Found(order_kw) =
        lo.ctx
            .scan_prev_keyword(span.start, SqlLabel(KW_ORDER), TokenLookback(3_usize))
    {
        span = SqlLowerCtx::union_spans(order_kw, span);
    }
    let node = lo.ctx.alloc_node(
        Node::OrderByClause,
        Role::OrderBy,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    if let Some(items) = lo.driver.results.get(base.0..) {
        for &item_node in items {
            lo.ctx.attach_child(node, item_node);
        }
    }
    lo.driver.truncate_results(base);
    lo.driver.push_node(node);
    Ok(())
}

/// Allocate `Node::LimitClause` and push its limit/offset expression steps onto `lo.driver`.
pub(super) fn enter_limit<'a>(lo: &mut Lowerer<'a, '_, '_>, clause: &'a LimitClause) {
    let span = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = lo.ctx.alloc_node(
        Node::LimitClause,
        Role::Limit,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    match clause {
        LimitClause::LimitOffset { limit, offset, .. } => {
            lo.driver.push_step(LowerStep::EmitNode(node));
            if let Some(off) = offset.as_ref() {
                lo.driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                lo.driver
                    .push_step(LowerStep::Clause(ClauseStep::FinishOffsetClause));
                lo.driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(&off.value, Role::None)));
            }
            if let Some(lim) = limit.as_ref() {
                lo.driver
                    .push_step(LowerStep::Clause(ClauseStep::AttachLimitExpr {
                        parent: node,
                    }));
                lo.driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::None)));
            }
        }
        LimitClause::OffsetCommaLimit { offset, limit } => {
            lo.driver
                .push_step(LowerStep::Clause(ClauseStep::FinishOffsetCommaLimit {
                    node,
                }));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(limit, Role::None)));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(offset, Role::Offset)));
        }
    }
}

/// Attach the lowered `LIMIT` expression onto `parent` and anchor the `LIMIT` keyword span.
pub(super) fn attach_limit_expr(
    lo: &mut Lowerer<'_, '_, '_>,
    parent: SqlNode,
) -> Result<(), LowerError> {
    let lim_node = lo.driver.pop_node()?;
    let lim_span = lo.ctx.node_span(lim_node);
    let mut span = lo.ctx.node_span(parent);
    if let SpanLookup::Found(kw_span) = lo.ctx.find_prev_keyword(lim_span.start, SqlLabel(KW_LIMIT))
    {
        span = SqlLowerCtx::union_spans(kw_span, span);
    }
    span = SqlLowerCtx::union_spans(span, lim_span);
    lo.ctx.set_span(parent, span);
    lo.ctx.attach_child(parent, lim_node);
    Ok(())
}

/// Finalize `OFFSET <expr>` from its lowered expression on `results`.
pub(super) fn finish_offset_clause(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    let off_expr = lo.driver.pop_node()?;
    let off_span = lo.ctx.node_span(off_expr);
    let off_clause_span = match lo
        .ctx
        .find_prev_keyword(off_span.start, SqlLabel(KW_OFFSET))
    {
        SpanLookup::Found(kw_span) => SqlLowerCtx::union_spans(kw_span, off_span),
        SpanLookup::Absent => off_span,
    };
    let off_node = lo.ctx.alloc_node(
        Node::OffsetClause,
        Role::Offset,
        off_clause_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(off_node, off_expr);
    lo.driver.push_node(off_node);
    Ok(())
}

/// Finalize `LIMIT offset, limit` from the two lowered expressions on `results`.
pub(super) fn finish_offset_comma_limit(
    lo: &mut Lowerer<'_, '_, '_>,
    node: SqlNode,
) -> Result<(), LowerError> {
    let lim_expr = lo.driver.pop_node()?;
    let off_expr = lo.driver.pop_node()?;
    let mut span = SqlLowerCtx::union_spans(lo.ctx.node_span(off_expr), lo.ctx.node_span(lim_expr));
    if let SpanLookup::Found(kw_span) = lo.ctx.find_prev_keyword(span.start, SqlLabel(KW_LIMIT)) {
        span = SqlLowerCtx::union_spans(kw_span, span);
    }
    lo.ctx.set_span(node, span);
    lo.ctx.attach_child(node, off_expr);
    lo.ctx.attach_child(node, lim_expr);
    lo.driver.push_node(node);
    Ok(())
}
