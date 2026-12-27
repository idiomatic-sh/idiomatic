//! Non-recursive SQL `WHERE`, `GROUP BY`, `ORDER BY`, and `LIMIT` / `OFFSET` clause lowering.

use super::super::constants::{
    KW_ASC, KW_DESC, KW_FIRST, KW_GROUP, KW_LAST, KW_LIMIT, KW_NULLS, KW_OFFSET, KW_ORDER,
    KW_USING, KW_WHERE,
};
use super::super::types::{DecodedRange, NodeLink, SpanLookup, SqlLabel, SqlNode, TokenLookback};
use super::builder::{LowerCtx, QueryBridge};
use super::lower_expr;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use sqlparser::ast::{
    Expr, GroupByExpr, LimitClause, OrderBy, OrderByExpr, OrderByKind, OrderBySort, Spanned as _,
};

/// Lower a `WHERE <expr>` clause, anchoring its span on the preceding `WHERE` keyword.
pub(super) fn lower_where_clause<Q>(ctx: &mut LowerCtx<'_>, expr: &Expr) -> SqlNode
where
    Q: QueryBridge,
{
    let cond = lower_expr::lower_expr::<Q>(ctx, expr, Role::Condition);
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
    node
}

/// Lower a `GROUP BY` clause when non-empty.
pub(super) fn lower_group_by<Q>(ctx: &mut LowerCtx<'_>, group_by: &GroupByExpr) -> NodeLink
where
    Q: QueryBridge,
{
    match group_by {
        GroupByExpr::All(_) => {
            let span = ctx.raw_span(group_by.span());
            NodeLink::Node(ctx.alloc_node(
                Node::GroupByClause,
                Role::GroupBy,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            ))
        }
        GroupByExpr::Expressions(exprs, _) if !exprs.is_empty() => {
            let mut span = ByteSpan {
                start: ctx.bom,
                end: ctx.bom,
            };
            let mut children = Vec::with_capacity(exprs.len());
            for expr in exprs {
                let child = lower_expr::lower_expr::<Q>(ctx, expr, Role::None);
                span = LowerCtx::union_spans(span, ctx.node_span(child));
                children.push(child);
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
            for child in children {
                ctx.attach_child(node, child);
            }
            NodeLink::Node(node)
        }
        GroupByExpr::Expressions(_, _) => NodeLink::None,
    }
}

/// Lower an `ORDER BY` clause.
pub(super) fn lower_order_by<Q>(ctx: &mut LowerCtx<'_>, order_by: &OrderBy) -> SqlNode
where
    Q: QueryBridge,
{
    match &order_by.kind {
        OrderByKind::Expressions(exprs) => build_order_by_list::<Q>(ctx, exprs),
        OrderByKind::All(_) => {
            let span = ctx.raw_span(order_by.span());
            ctx.alloc_node(
                Node::OrderByClause,
                Role::OrderBy,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            )
        }
    }
}

/// Lower a list of `OrderByExpr` items into an `OrderByClause`.
pub(super) fn build_order_by_list<Q>(ctx: &mut LowerCtx<'_>, exprs: &[OrderByExpr]) -> SqlNode
where
    Q: QueryBridge,
{
    let mut span = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let mut items = Vec::with_capacity(exprs.len());
    for item in exprs {
        let item_node = lower_order_by_item::<Q>(ctx, item);
        span = LowerCtx::union_spans(span, ctx.node_span(item_node));
        items.push(item_node);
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
    for item_node in items {
        ctx.attach_child(node, item_node);
    }
    node
}

/// Lower a single `OrderByExpr` (`expr [ASC|DESC] [NULLS FIRST|LAST]`).
fn lower_order_by_item<Q>(ctx: &mut LowerCtx<'_>, item: &OrderByExpr) -> SqlNode
where
    Q: QueryBridge,
{
    let expr_node = lower_expr::lower_expr::<Q>(ctx, &item.expr, Role::Operand);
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
    node
}

/// Lower a `LIMIT` / `OFFSET` clause.
pub(super) fn lower_limit_clause<Q>(ctx: &mut LowerCtx<'_>, clause: &LimitClause) -> SqlNode
where
    Q: QueryBridge,
{
    let mut span = ctx.raw_span(clause.span());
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
            if let Some(lim) = limit.as_ref() {
                let lim_node = lower_expr::lower_expr::<Q>(ctx, lim, Role::None);
                let lim_span = ctx.node_span(lim_node);
                if let SpanLookup::Found(kw_span) =
                    ctx.find_prev_keyword(lim_span.start, SqlLabel(KW_LIMIT))
                {
                    span = LowerCtx::union_spans(kw_span, span);
                }
                span = LowerCtx::union_spans(span, lim_span);
                ctx.attach_child(node, lim_node);
            }
            if let Some(off) = offset.as_ref() {
                let off_expr = lower_expr::lower_expr::<Q>(ctx, &off.value, Role::None);
                let off_span = ctx.node_span(off_expr);
                let off_clause_span =
                    match ctx.find_prev_keyword(off_span.start, SqlLabel(KW_OFFSET)) {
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
                span = LowerCtx::union_spans(span, off_clause_span);
                ctx.attach_child(node, off_node);
            }
        }
        LimitClause::OffsetCommaLimit { offset, limit } => {
            let off_expr = lower_expr::lower_expr::<Q>(ctx, offset, Role::Offset);
            let lim_expr = lower_expr::lower_expr::<Q>(ctx, limit, Role::None);
            span = LowerCtx::union_spans(ctx.node_span(off_expr), ctx.node_span(lim_expr));
            if let SpanLookup::Found(kw_span) =
                ctx.find_prev_keyword(span.start, SqlLabel(KW_LIMIT))
            {
                span = LowerCtx::union_spans(kw_span, span);
            }
            ctx.attach_child(node, off_expr);
            ctx.attach_child(node, lim_expr);
        }
    }
    ctx.set_span(node, span);
    node
}
