//! Query, CTE, SELECT, GROUP BY, HAVING, ORDER BY, and LIMIT AST lowering.

use super::super::constants::{
    KW_AS, KW_ASC, KW_DESC, KW_FIRST, KW_GROUP, KW_HAVING, KW_LAST, KW_LIMIT, KW_NULLS, KW_OFFSET,
    KW_ORDER, KW_USING, KW_WHERE, SET_EXCEPT, SET_EXCEPT_ALL, SET_EXCEPT_DISTINCT, SET_INTERSECT,
    SET_INTERSECT_ALL, SET_INTERSECT_DISTINCT, SET_UNION, SET_UNION_ALL, SET_UNION_DISTINCT,
    STAR_TEXT,
};
use super::super::types::{
    DecodedRange, NodeLink, SpanLookup, SqlLabel, SqlNode, SqlSlice, TokenLookback,
};
use super::builder::{LowerCtx, QueryBridge};
use super::{lower_expr, lower_from};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use sqlparser::ast::{
    Cte, Expr, GroupByExpr, LimitClause, OrderBy, OrderByExpr, OrderByKind, OrderBySort, Query,
    Select, SelectItem, SelectItemQualifiedWildcardKind, SetExpr, SetOperator, SetQuantifier,
    Spanned as _, TableWithJoins, With,
};

/// Zero-sized bridge type wiring query lowering back into `lower_expr` and `lower_from`.
pub(super) struct QueryLowerer;

impl QueryBridge for QueryLowerer {
    fn lower_query(ctx: &mut LowerCtx<'_>, query: &Query, role: Role) -> SqlNode {
        build_query(ctx, query, role)
    }

    fn lower_order_by_list(ctx: &mut LowerCtx<'_>, exprs: &[OrderByExpr]) -> SqlNode {
        build_order_by_list(ctx, exprs)
    }
}

/// Lower a `FROM` clause bound to `QueryLowerer`.
pub(super) fn lower_from_clause(ctx: &mut LowerCtx<'_>, tables: &[TableWithJoins]) -> SqlNode {
    lower_from::lower_from::<QueryLowerer>(ctx, tables)
}

/// Lower a `TableWithJoins` node bound to `QueryLowerer`.
pub(super) fn lower_table_with_joins(ctx: &mut LowerCtx<'_>, twj: &TableWithJoins) -> SqlNode {
    lower_from::lower_table_with_joins::<QueryLowerer>(ctx, twj)
}

/// Lower a `WHERE <expr>` clause, anchoring its span on the preceding `WHERE` keyword.
pub(super) fn lower_where_clause(ctx: &mut LowerCtx<'_>, expr: &Expr) -> SqlNode {
    let cond = lower_expr::lower_expr::<QueryLowerer>(ctx, expr, Role::Condition);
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

/// Lower a SQL `Query` (including optional `WITH`, body, `ORDER BY`, `LIMIT`).
pub(super) fn lower_query(ctx: &mut LowerCtx<'_>, query: &Query, role: Role) -> SqlNode {
    build_query(ctx, query, role)
}

/// Core implementation lowering a SQL `Query` into a `Node::Query` subtree.
fn build_query(ctx: &mut LowerCtx<'_>, query: &Query, role: Role) -> SqlNode {
    let mut span = ctx.raw_span(query.span());
    let node = ctx.alloc_node(
        Node::Query,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );

    if let Some(with) = query.with.as_ref() {
        let with_node = lower_with(ctx, with);
        span = LowerCtx::union_spans(span, ctx.node_span(with_node));
        ctx.attach_child(node, with_node);
    }

    let body_node = lower_set_expr(ctx, &query.body, Role::Body);
    span = LowerCtx::union_spans(span, ctx.node_span(body_node));
    ctx.attach_child(node, body_node);

    if let Some(order_by) = query.order_by.as_ref() {
        let order_node = lower_order_by(ctx, order_by);
        span = LowerCtx::union_spans(span, ctx.node_span(order_node));
        ctx.attach_child(node, order_node);
    }

    if let Some(limit_clause) = query.limit_clause.as_ref() {
        let limit_node = lower_limit_clause(ctx, limit_clause);
        span = LowerCtx::union_spans(span, ctx.node_span(limit_node));
        ctx.attach_child(node, limit_node);
    } else if let Some(fetch) = query.fetch.as_ref() {
        let fetch_span = ctx.raw_span(fetch.span());
        let limit_node = ctx.alloc_node(
            Node::LimitClause,
            Role::Limit,
            fetch_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        span = LowerCtx::union_spans(span, fetch_span);
        ctx.attach_child(node, limit_node);
    } else {
        // Query has neither LIMIT nor FETCH clause.
    }

    ctx.set_span(node, span);
    node
}

/// Lower a `WITH [RECURSIVE] cte, ...` clause.
fn lower_with(ctx: &mut LowerCtx<'_>, with: &With) -> SqlNode {
    let mut span = LowerCtx::union_spans(
        ctx.raw_span(with.with_token.0.span),
        ctx.raw_span(with.span()),
    );
    let node = ctx.alloc_node(
        Node::WithClause,
        Role::With,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    for cte in &with.cte_tables {
        let cte_node = lower_cte(ctx, cte);
        span = LowerCtx::union_spans(span, ctx.node_span(cte_node));
        ctx.attach_child(node, cte_node);
    }
    ctx.set_span(node, span);
    node
}

/// Lower a single CTE (`name AS (query)`).
fn lower_cte(ctx: &mut LowerCtx<'_>, cte: &Cte) -> SqlNode {
    let mut span = LowerCtx::union_spans(
        ctx.raw_span(cte.span()),
        ctx.raw_span(cte.closing_paren_token.0.span),
    );
    let name = ctx.intern_text(SqlSlice(cte.alias.name.value.as_str()));
    let node = ctx.alloc_node(
        Node::Cte,
        Role::None,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    let query_node = lower_query(ctx, &cte.query, Role::Body);
    span = LowerCtx::union_spans(span, ctx.node_span(query_node));
    ctx.set_span(node, span);
    ctx.attach_child(node, query_node);
    node
}

/// Pending work item for iterative `SetExpr` lowering.
enum SetExprStep<'a> {
    /// Lower a `SetExpr` subtree under `role`.
    Enter(&'a SetExpr, Role),
    /// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
    Combine {
        /// Binary set operator.
        op: SetOperator,
        /// Quantifier (`ALL`, `DISTINCT`, etc.).
        quantifier: SetQuantifier,
        /// Structural role of the resulting node.
        role: Role,
    },
}

/// Lower a `SetExpr` (`SELECT`, `SetOperation`, parenthesized `Query`, `VALUES`, etc.) iteratively.
fn lower_set_expr(ctx: &mut LowerCtx<'_>, root: &SetExpr, root_role: Role) -> SqlNode {
    let mut stack = vec![SetExprStep::Enter(root, root_role)];
    let mut results: Vec<SqlNode> = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            SetExprStep::Combine {
                op,
                quantifier,
                role,
            } => {
                let Some(right_node) = results.pop() else {
                    continue;
                };
                let Some(left_node) = results.pop() else {
                    results.push(right_node);
                    continue;
                };
                let span =
                    LowerCtx::union_spans(ctx.node_span(left_node), ctx.node_span(right_node));
                let name = ctx.intern_label(set_operation_label(op, quantifier));
                let node = ctx.alloc_node(
                    Node::SetOperation,
                    role,
                    span,
                    NodeOperator::Absent,
                    name,
                    DecodedRange::Absent,
                );
                ctx.attach_child(node, left_node);
                ctx.attach_child(node, right_node);
                results.push(node);
            }
            SetExprStep::Enter(expr, role) => match expr {
                SetExpr::SetOperation {
                    op,
                    set_quantifier,
                    left,
                    right,
                } => {
                    stack.push(SetExprStep::Combine {
                        op: *op,
                        quantifier: *set_quantifier,
                        role,
                    });
                    stack.push(SetExprStep::Enter(right, Role::Right));
                    stack.push(SetExprStep::Enter(left, Role::Left));
                }
                SetExpr::Select(select) => results.push(lower_select(ctx, select, role)),
                SetExpr::Query(inner) => {
                    let node = build_query(ctx, inner, role);
                    let wrapped = ctx.wrap_parens(ctx.node_span(node));
                    ctx.set_span(node, wrapped);
                    results.push(node);
                }
                SetExpr::Values(values) => results.push(lower_values(ctx, values, role)),
                SetExpr::Insert(stmt)
                | SetExpr::Update(stmt)
                | SetExpr::Delete(stmt)
                | SetExpr::Merge(stmt) => {
                    let span = ctx.raw_span(stmt.span());
                    results.push(ctx.alloc_node(
                        Node::OtherStmt,
                        role,
                        span,
                        NodeOperator::Absent,
                        DecodedRange::Absent,
                        DecodedRange::Absent,
                    ));
                }
                SetExpr::Table(table) => {
                    let span = table.table_name.as_ref().map_or(
                        ByteSpan {
                            start: ctx.bom,
                            end: ctx.bom,
                        },
                        |ident| ctx.raw_span(ident.span),
                    );
                    let name = table
                        .table_name
                        .as_ref()
                        .map_or(DecodedRange::Absent, |ident| {
                            ctx.intern_text(SqlSlice(ident.value.as_str()))
                        });
                    results.push(ctx.alloc_node(
                        Node::TableRef,
                        role,
                        span,
                        NodeOperator::Absent,
                        name,
                        DecodedRange::Absent,
                    ));
                }
            },
        }
    }
    results.pop().unwrap_or(SqlNode(0_u32))
}

/// Lower a `VALUES (...)` row list into a `Node::Values` production.
fn lower_values(ctx: &mut LowerCtx<'_>, values: &sqlparser::ast::Values, role: Role) -> SqlNode {
    let span = ctx.raw_span(values.span());
    let node = ctx.alloc_node(
        Node::Values,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    for item in values.rows.iter().flat_map(|row| row.content.iter()) {
        let expr_node = lower_expr::lower_expr::<QueryLowerer>(ctx, item, Role::None);
        ctx.attach_child(node, expr_node);
    }
    node
}

/// Canonical pure SQL set-operation label combining operator and quantifier.
const fn set_operation_label(op: SetOperator, quantifier: SetQuantifier) -> SqlLabel {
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

/// Lower a `SELECT` specification.
fn lower_select(ctx: &mut LowerCtx<'_>, select: &Select, role: Role) -> SqlNode {
    let sel_tok = ctx.raw_span(select.select_token.0.span);
    let mut span = LowerCtx::union_spans(sel_tok, ctx.raw_span(select.span()));
    let node = ctx.alloc_node(
        Node::Select,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );

    let mut last_item_end = sel_tok.end;
    for item in &select.projection {
        let item_node = lower_select_item(ctx, item);
        let item_span = ctx.node_span(item_node);
        last_item_end = last_item_end.max(item_span.end);
        span = LowerCtx::union_spans(span, item_span);
        ctx.attach_child(node, item_node);
    }

    let comma_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Comma));
    if let SpanLookup::Found(trailing_comma) = ctx.find_next_token(last_item_end, comma_kind) {
        span = LowerCtx::union_spans(span, trailing_comma);
    }

    if !select.from.is_empty() {
        let from_node = lower_from_clause(ctx, &select.from);
        span = LowerCtx::union_spans(span, ctx.node_span(from_node));
        ctx.attach_child(node, from_node);
    }

    if let Some(selection) = select.selection.as_ref() {
        let where_node = lower_where_clause(ctx, selection);
        span = LowerCtx::union_spans(span, ctx.node_span(where_node));
        ctx.attach_child(node, where_node);
    }

    if let NodeLink::Node(group_node) = lower_group_by(ctx, &select.group_by) {
        span = LowerCtx::union_spans(span, ctx.node_span(group_node));
        ctx.attach_child(node, group_node);
    }

    if let Some(having) = select.having.as_ref() {
        let cond = lower_expr::lower_expr::<QueryLowerer>(ctx, having, Role::Condition);
        let cond_span = ctx.node_span(cond);
        let having_span = match ctx.find_prev_keyword(cond_span.start, SqlLabel(KW_HAVING)) {
            SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, cond_span),
            SpanLookup::Absent => cond_span,
        };
        let having_node = ctx.alloc_node(
            Node::HavingClause,
            Role::Having,
            having_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        ctx.attach_child(having_node, cond);
        span = LowerCtx::union_spans(span, having_span);
        ctx.attach_child(node, having_node);
    }

    ctx.set_span(node, span);
    node
}

/// Lower one `SelectItem` in a `SELECT` projection list.
fn lower_select_item(ctx: &mut LowerCtx<'_>, item: &SelectItem) -> SqlNode {
    match item {
        SelectItem::UnnamedExpr(expr) => {
            let expr_node = lower_expr::lower_expr::<QueryLowerer>(ctx, expr, Role::Operand);
            wrap_select_item(ctx, expr_node, NodeLink::None)
        }
        SelectItem::ExprWithAlias { expr, alias } => {
            let expr_node = lower_expr::lower_expr::<QueryLowerer>(ctx, expr, Role::Operand);
            let alias_ident_span = ctx.raw_span(alias.span);
            let alias_span = match ctx.find_prev_keyword(alias_ident_span.start, SqlLabel(KW_AS)) {
                SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, alias_ident_span),
                SpanLookup::Absent => alias_ident_span,
            };
            let alias_name = ctx.intern_text(SqlSlice(alias.value.as_str()));
            let alias_node = ctx.alloc_node(
                Node::ColumnAlias,
                Role::Alias,
                alias_span,
                NodeOperator::Absent,
                alias_name,
                DecodedRange::Absent,
            );
            wrap_select_item(ctx, expr_node, NodeLink::Node(alias_node))
        }
        SelectItem::ExprWithAliases { expr, aliases } => {
            let expr_node = lower_expr::lower_expr::<QueryLowerer>(ctx, expr, Role::Operand);
            let node = wrap_select_item(ctx, expr_node, NodeLink::None);
            let mut span = ctx.node_span(node);
            for alias in aliases {
                let alias_span = ctx.raw_span(alias.span);
                let alias_name = ctx.intern_text(SqlSlice(alias.value.as_str()));
                let alias_node = ctx.alloc_node(
                    Node::ColumnAlias,
                    Role::Alias,
                    alias_span,
                    NodeOperator::Absent,
                    alias_name,
                    DecodedRange::Absent,
                );
                span = LowerCtx::union_spans(span, alias_span);
                ctx.attach_child(node, alias_node);
            }
            ctx.set_span(node, span);
            node
        }
        SelectItem::QualifiedWildcard(kind, opts) => {
            let span = LowerCtx::union_spans(ctx.raw_span(kind.span()), ctx.raw_span(opts.span()));
            let qualified = match kind {
                SelectItemQualifiedWildcardKind::ObjectName(obj) => {
                    ctx.intern_qualified_wildcard(obj)
                }
                SelectItemQualifiedWildcardKind::Expr(_) => DecodedRange::Absent,
            };
            let star = ctx.intern_label(SqlLabel(STAR_TEXT));
            let wild = ctx.alloc_node(
                Node::Wildcard,
                Role::Operand,
                span,
                NodeOperator::Absent,
                star,
                qualified,
            );
            wrap_select_item(ctx, wild, NodeLink::None)
        }
        SelectItem::Wildcard(opts) => {
            let span = ctx.raw_span(opts.span());
            let star = ctx.intern_label(SqlLabel(STAR_TEXT));
            let wild = ctx.alloc_node(
                Node::Wildcard,
                Role::Operand,
                span,
                NodeOperator::Absent,
                star,
                DecodedRange::Absent,
            );
            wrap_select_item(ctx, wild, NodeLink::None)
        }
    }
}

/// Allocate a `SelectItem` wrapper around `operand` and an optional `alias`.
fn wrap_select_item(ctx: &mut LowerCtx<'_>, operand: SqlNode, alias: NodeLink) -> SqlNode {
    let mut span = ctx.node_span(operand);
    if let NodeLink::Node(alias_node) = alias {
        span = LowerCtx::union_spans(span, ctx.node_span(alias_node));
    }
    let node = ctx.alloc_node(
        Node::SelectItem,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, operand);
    if let NodeLink::Node(alias_node) = alias {
        ctx.attach_child(node, alias_node);
    }
    node
}

/// Lower a `GROUP BY` clause when non-empty.
fn lower_group_by(ctx: &mut LowerCtx<'_>, group_by: &GroupByExpr) -> NodeLink {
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
                let child = lower_expr::lower_expr::<QueryLowerer>(ctx, expr, Role::None);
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
fn lower_order_by(ctx: &mut LowerCtx<'_>, order_by: &OrderBy) -> SqlNode {
    match &order_by.kind {
        OrderByKind::Expressions(exprs) => build_order_by_list(ctx, exprs),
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
fn build_order_by_list(ctx: &mut LowerCtx<'_>, exprs: &[OrderByExpr]) -> SqlNode {
    let mut span = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let mut items = Vec::with_capacity(exprs.len());
    for item in exprs {
        let item_node = lower_order_by_item(ctx, item);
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
fn lower_order_by_item(ctx: &mut LowerCtx<'_>, item: &OrderByExpr) -> SqlNode {
    let expr_node = lower_expr::lower_expr::<QueryLowerer>(ctx, &item.expr, Role::Operand);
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
fn lower_limit_clause(ctx: &mut LowerCtx<'_>, clause: &LimitClause) -> SqlNode {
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
                let lim_node = lower_expr::lower_expr::<QueryLowerer>(ctx, lim, Role::None);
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
                let off_expr = lower_expr::lower_expr::<QueryLowerer>(ctx, &off.value, Role::None);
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
            let off_expr = lower_expr::lower_expr::<QueryLowerer>(ctx, offset, Role::Offset);
            let lim_expr = lower_expr::lower_expr::<QueryLowerer>(ctx, limit, Role::None);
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
