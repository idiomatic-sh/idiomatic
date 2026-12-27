//! Iterative SQL `WHERE`, `HAVING`, `GROUP BY`, `ORDER BY`, and `LIMIT` / `OFFSET` clause steps.

use super::super::constants::{
    KW_ASC, KW_DESC, KW_FIRST, KW_GROUP, KW_HAVING, KW_LAST, KW_LIMIT, KW_NULLS, KW_OFFSET,
    KW_ORDER, KW_USING, KW_WHERE,
};
use super::super::types::{DecodedRange, LowerError, SpanLookup, SqlLabel, SqlNode, TokenLookback};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr::ExprStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use sqlparser::ast::{GroupByExpr, LimitClause, OrderBy, OrderByExpr, OrderByKind, OrderBySort};

/// Pending work item for iterative SQL clause lowering on `LowerDriver`.
#[derive(Clone, Copy)]
pub(super) enum ClauseStep<'a> {
    /// Finalize `WHERE <cond>` from the top lowered condition on `results`.
    FinishWhere,
    /// Finalize `HAVING <cond>` from the top lowered condition on `results`.
    FinishHaving,
    /// Lower a `GROUP BY` clause and push its `SqlNode` onto `results`.
    EnterGroupBy(&'a GroupByExpr),
    /// Finalize `GROUP BY expr, ...` from `count` lowered expressions on `results`.
    FinishGroupBy {
        /// Number of lowered grouping expressions on `results`.
        count: usize,
    },
    /// Lower an `ORDER BY` clause and push its `SqlNode` onto `results`.
    EnterOrderBy(&'a OrderBy),
    /// Lower a list of `OrderByExpr` items into `Node::OrderByClause` on `results`.
    EnterOrderByList(&'a [OrderByExpr]),
    /// Finalize one `OrderByItem` from its lowered operand expression on `results`.
    FinishOrderByItem(&'a OrderByExpr),
    /// Finalize `ORDER BY item, ...` from `count` lowered `OrderByItem` nodes on `results`.
    FinishOrderByList {
        /// Number of lowered `OrderByItem` children on `results`.
        count: usize,
    },
    /// Lower a `LIMIT` / `OFFSET` clause and push its `SqlNode` onto `results`.
    EnterLimit(&'a LimitClause),
    /// Attach the lowered `LIMIT` expression onto `parent` and anchor the `LIMIT` keyword span.
    AttachLimitExpr {
        /// Pre-allocated `Node::LimitClause`.
        parent: SqlNode,
    },
    /// Finalize `OFFSET <expr>` from its lowered expression on `results`.
    FinishOffsetClause,
    /// Finalize MySQL-style `LIMIT offset, limit` from two lowered expressions on `results`.
    FinishOffsetCommaLimit {
        /// Pre-allocated `Node::LimitClause`.
        node: SqlNode,
    },
}

/// Execute one iterative clause-lowering step on `driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_clause<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    step: ClauseStep<'a>,
) -> Result<(), LowerError> {
    match step {
        ClauseStep::FinishWhere => finish_where(ctx, driver)?,
        ClauseStep::FinishHaving => finish_having(ctx, driver)?,
        ClauseStep::EnterGroupBy(group_by) => enter_group_by(ctx, driver, group_by),
        ClauseStep::FinishGroupBy { count } => finish_group_by(ctx, driver, count)?,
        ClauseStep::EnterOrderBy(order_by) => enter_order_by(ctx, driver, order_by),
        ClauseStep::EnterOrderByList(exprs) => enter_order_by_list(driver, exprs),
        ClauseStep::FinishOrderByItem(item) => finish_order_by_item(ctx, driver, item)?,
        ClauseStep::FinishOrderByList { count } => finish_order_by_list(ctx, driver, count)?,
        ClauseStep::EnterLimit(clause) => enter_limit(ctx, driver, clause),
        ClauseStep::AttachLimitExpr { parent } => attach_limit_expr(ctx, driver, parent)?,
        ClauseStep::FinishOffsetClause => finish_offset_clause(ctx, driver)?,
        ClauseStep::FinishOffsetCommaLimit { node } => {
            finish_offset_comma_limit(ctx, driver, node)?;
        }
    }
    Ok(())
}

/// Finalize a `WHERE <expr>` clause from its lowered condition on `results`.
fn finish_where(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'_>) -> Result<(), LowerError> {
    let cond = driver.pop_node()?;
    let cond_span = ctx.node_span(cond);
    let where_span = match ctx.find_prev_keyword(cond_span.start, SqlLabel(KW_WHERE)) {
        SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, cond_span),
        SpanLookup::Absent => cond_span,
    };
    let node = ctx.alloc_node(
        Node::WhereClause,
        Role::Where,
        where_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, cond);
    driver.push_node(node);
    Ok(())
}

/// Finalize a `HAVING <expr>` clause from its lowered condition on `results`.
fn finish_having(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'_>) -> Result<(), LowerError> {
    let cond = driver.pop_node()?;
    let cond_span = ctx.node_span(cond);
    let having_span = match ctx.find_prev_keyword(cond_span.start, SqlLabel(KW_HAVING)) {
        SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, cond_span),
        SpanLookup::Absent => cond_span,
    };
    let node = ctx.alloc_node(
        Node::HavingClause,
        Role::Having,
        having_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, cond);
    driver.push_node(node);
    Ok(())
}

/// Schedule lowering of a `GROUP BY` clause onto `driver`.
fn enter_group_by<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    group_by: &'a GroupByExpr,
) {
    match group_by {
        GroupByExpr::All(_) => {
            let span = ByteSpan {
                start: ctx.bom,
                end: ctx.bom,
            };
            driver.push_node(ctx.alloc_node(
                Node::GroupByClause,
                Role::GroupBy,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            ));
        }
        GroupByExpr::Expressions(exprs, _) => {
            driver.push_step(LowerStep::Clause(ClauseStep::FinishGroupBy {
                count: exprs.len(),
            }));
            for expr in exprs.iter().rev() {
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
            }
        }
    }
}

/// Allocate `Node::GroupByClause` from `count` lowered grouping expressions on `results`.
fn finish_group_by(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    count: usize,
) -> Result<(), LowerError> {
    let base = driver.checked_base(count)?;
    let mut span = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    for &child in driver.results.get(base..).unwrap_or_default() {
        span = LowerCtx::union_spans(span, ctx.node_span(child));
    }
    if let SpanLookup::Found(group_kw) =
        ctx.scan_prev_keyword(span.start, SqlLabel(KW_GROUP), TokenLookback(3_usize))
    {
        span = LowerCtx::union_spans(group_kw, span);
    }
    let node = ctx.alloc_node(
        Node::GroupByClause,
        Role::GroupBy,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    for &child in driver.results.get(base..).unwrap_or_default() {
        ctx.attach_child(node, child);
    }
    driver.results.truncate(base);
    driver.push_node(node);
    Ok(())
}

/// Schedule lowering of an `ORDER BY` clause onto `driver`.
fn enter_order_by<'a>(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'a>, order_by: &'a OrderBy) {
    match &order_by.kind {
        OrderByKind::Expressions(exprs) => enter_order_by_list(driver, exprs),
        OrderByKind::All(_) => {
            let span = ByteSpan {
                start: ctx.bom,
                end: ctx.bom,
            };
            driver.push_node(ctx.alloc_node(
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

/// Schedule lowering of an `OrderByExpr` list onto `driver`.
fn enter_order_by_list<'a>(driver: &mut LowerDriver<'a>, exprs: &'a [OrderByExpr]) {
    driver.push_step(LowerStep::Clause(ClauseStep::FinishOrderByList {
        count: exprs.len(),
    }));
    for item in exprs.iter().rev() {
        driver.push_step(LowerStep::Clause(ClauseStep::FinishOrderByItem(item)));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &item.expr,
            Role::Operand,
        )));
    }
}

/// Finalize a single `OrderByItem` (`expr [ASC|DESC] [NULLS FIRST|LAST]`) from its operand on `results`.
fn finish_order_by_item(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    item: &OrderByExpr,
) -> Result<(), LowerError> {
    let expr_node = driver.pop_node()?;
    let mut span = ctx.node_span(expr_node);
    let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
    let idx = ctx
        .storage
        .lexemes
        .partition_point(|lex| lex.span.start < span.end);
    for lex in ctx.storage.lexemes.get(idx..).unwrap_or_default() {
        if lex.significance == TokenSignificance::Trivia {
            continue;
        }
        if lex.kind == kw_kind {
            let text = ctx.raw_text(lex.span).0;
            if text.eq_ignore_ascii_case(KW_ASC)
                || text.eq_ignore_ascii_case(KW_DESC)
                || text.eq_ignore_ascii_case(KW_NULLS)
                || text.eq_ignore_ascii_case(KW_FIRST)
                || text.eq_ignore_ascii_case(KW_LAST)
            {
                span = LowerCtx::union_spans(span, lex.span);
                continue;
            }
        }
        break;
    }
    let dir_name = match &item.options.sort {
        Some(OrderBySort::Asc) => ctx.intern_label(SqlLabel(KW_ASC)),
        Some(OrderBySort::Desc) => ctx.intern_label(SqlLabel(KW_DESC)),
        Some(OrderBySort::Using(_)) => ctx.intern_label(SqlLabel(KW_USING)),
        None => DecodedRange::Absent,
    };
    let node = ctx.alloc_node(
        Node::OrderByItem,
        Role::None,
        span,
        NodeOperator::Absent,
        dir_name,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, expr_node);
    driver.push_node(node);
    Ok(())
}

/// Allocate `Node::OrderByClause` from `count` lowered `OrderByItem` nodes on `results`.
fn finish_order_by_list(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    count: usize,
) -> Result<(), LowerError> {
    let base = driver.checked_base(count)?;
    let mut span = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    for &item_node in driver.results.get(base..).unwrap_or_default() {
        span = LowerCtx::union_spans(span, ctx.node_span(item_node));
    }
    if let SpanLookup::Found(order_kw) =
        ctx.scan_prev_keyword(span.start, SqlLabel(KW_ORDER), TokenLookback(3_usize))
    {
        span = LowerCtx::union_spans(order_kw, span);
    }
    let node = ctx.alloc_node(
        Node::OrderByClause,
        Role::OrderBy,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    for &item_node in driver.results.get(base..).unwrap_or_default() {
        ctx.attach_child(node, item_node);
    }
    driver.results.truncate(base);
    driver.push_node(node);
    Ok(())
}

/// Allocate `Node::LimitClause` and push its limit/offset expression steps onto `driver`.
fn enter_limit<'a>(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'a>, clause: &'a LimitClause) {
    let span = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = ctx.alloc_node(
        Node::LimitClause,
        Role::Limit,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    match clause {
        LimitClause::LimitOffset { limit, offset, .. } => {
            driver.push_step(LowerStep::EmitNode(node));
            if let Some(off) = offset.as_ref() {
                driver.push_step(LowerStep::AttachAndUnion { parent: node });
                driver.push_step(LowerStep::Clause(ClauseStep::FinishOffsetClause));
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(&off.value, Role::None)));
            }
            if let Some(lim) = limit.as_ref() {
                driver.push_step(LowerStep::Clause(ClauseStep::AttachLimitExpr {
                    parent: node,
                }));
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::None)));
            }
        }
        LimitClause::OffsetCommaLimit { offset, limit } => {
            driver.push_step(LowerStep::Clause(ClauseStep::FinishOffsetCommaLimit {
                node,
            }));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(limit, Role::None)));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(offset, Role::Offset)));
        }
    }
}

/// Attach the lowered `LIMIT` expression onto `parent` and anchor the `LIMIT` keyword span.
fn attach_limit_expr(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    parent: SqlNode,
) -> Result<(), LowerError> {
    let lim_node = driver.pop_node()?;
    let lim_span = ctx.node_span(lim_node);
    let mut span = ctx.node_span(parent);
    if let SpanLookup::Found(kw_span) = ctx.find_prev_keyword(lim_span.start, SqlLabel(KW_LIMIT)) {
        span = LowerCtx::union_spans(kw_span, span);
    }
    span = LowerCtx::union_spans(span, lim_span);
    ctx.set_span(parent, span);
    ctx.attach_child(parent, lim_node);
    Ok(())
}

/// Finalize `OFFSET <expr>` from its lowered expression on `results`.
fn finish_offset_clause(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
) -> Result<(), LowerError> {
    let off_expr = driver.pop_node()?;
    let off_span = ctx.node_span(off_expr);
    let off_clause_span = match ctx.find_prev_keyword(off_span.start, SqlLabel(KW_OFFSET)) {
        SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, off_span),
        SpanLookup::Absent => off_span,
    };
    let off_node = ctx.alloc_node(
        Node::OffsetClause,
        Role::Offset,
        off_clause_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(off_node, off_expr);
    driver.push_node(off_node);
    Ok(())
}

/// Finalize `LIMIT offset, limit` from the two lowered expressions on `results`.
fn finish_offset_comma_limit(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    node: SqlNode,
) -> Result<(), LowerError> {
    let lim_expr = driver.pop_node()?;
    let off_expr = driver.pop_node()?;
    let mut span = LowerCtx::union_spans(ctx.node_span(off_expr), ctx.node_span(lim_expr));
    if let SpanLookup::Found(kw_span) = ctx.find_prev_keyword(span.start, SqlLabel(KW_LIMIT)) {
        span = LowerCtx::union_spans(kw_span, span);
    }
    ctx.set_span(node, span);
    ctx.attach_child(node, off_expr);
    ctx.attach_child(node, lim_expr);
    driver.push_node(node);
    Ok(())
}
