//! Iterative Query, CTE, `SetExpr`, `SELECT`, and `SelectItem` AST lowering steps.

use super::super::constants::{KW_AS, KW_FETCH, KW_VALUE, KW_VALUES, STAR_TEXT};
use super::super::schemas;
use super::super::types::{
    DecodedRange, LowerError, NodeLink, SpanLookup, SqlLabel, SqlNode, SqlSlice, TokenLookback,
};
use super::builder::SqlLowerCtx;
use super::lower_query_clauses;
use super::lower_state::{
    ClauseStep, ExprStep, FromStep, LowerStep, Lowerer, QueryStep, SelectItemTail, ValueKeywordForm,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    Cte, Fetch, GroupByExpr, Query, Select, SelectItem, SelectItemQualifiedWildcardKind, SetExpr,
    SetOperator, SetQuantifier, Values, With,
};

/// Execute one iterative query-lowering step on `lo.driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_query<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    step: QueryStep<'a>,
) -> Result<(), LowerError> {
    match step {
        QueryStep::EnterQuery(query, role) => enter_query(lo, query, role),
        QueryStep::EnterFetch { parent, fetch } => enter_fetch(lo, parent, fetch),
        QueryStep::FinishFetch { limit_node } => finish_fetch(lo, limit_node),
        QueryStep::EnterWith(with) => enter_with(lo, with),
        QueryStep::EnterCte { with_node, cte } => enter_cte(lo, with_node, cte),
        QueryStep::EnterSetExpr(expr, role) => enter_set_expr(lo, expr, role),
        QueryStep::EnterSelect(select, role) => enter_select(lo, select, role),
        QueryStep::FinishValues {
            values_node,
            value_keyword,
        } => finish_values(lo, values_node, value_keyword),
        QueryStep::SetTopRole(role) => {
            let top = lo.driver.top_node()?;
            lo.ctx.set_field(top, role);
        }
        QueryStep::WrapParens => wrap_top_parens(lo)?,
        QueryStep::CombineSetOp {
            op,
            quantifier,
            role,
        } => combine_set_op(lo, op, quantifier, role)?,
        QueryStep::FinishSelectProjection {
            select_node,
            sel_tok_end,
        } => finish_select_projection(lo, select_node, sel_tok_end),
        QueryStep::EnterSelectItem(item) => enter_select_item(lo, item),
        QueryStep::FinishSelectItem(tail) => finish_select_item(lo, tail)?,
        QueryStep::FinishExprWildcardItem { wildcard_span } => {
            finish_expr_wildcard_item(lo, wildcard_span)?;
        }
    }
    Ok(())
}

/// Allocate `Node::Query` and push its `WITH`, body, `ORDER BY`, and `LIMIT`/`FETCH` steps onto `lo.driver`.
pub(super) fn enter_query<'a>(lo: &mut Lowerer<'a, '_, '_>, query: &'a Query, role: Role) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = lo.ctx.alloc_node(
        Node::Query,
        role,
        empty,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    if let Some(limit_clause) = query.limit_clause.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterLimit(limit_clause)));
    } else if let Some(fetch) = query.fetch.as_ref() {
        lo.driver.push_step(LowerStep::Query(QueryStep::EnterFetch {
            parent: node,
            fetch,
        }));
    } else {
        // Query has neither LIMIT nor FETCH clause.
    }
    if let Some(order_by) = query.order_by.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterOrderBy(order_by)));
    }
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: node });
    lo.driver
        .push_step(LowerStep::Query(QueryStep::EnterSetExpr(
            &query.body,
            Role::Body,
        )));
    if let Some(with) = query.with.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterWith(with)));
    }
}

/// Allocate `Node::LimitClause` for `FETCH` and schedule its optional quantity expression onto `lo.driver`.
pub(super) fn enter_fetch<'a>(lo: &mut Lowerer<'a, '_, '_>, parent: SqlNode, fetch: &'a Fetch) {
    let parent_end = lo.ctx.node_span(parent).end;
    let init_span = ByteSpan {
        start: parent_end,
        end: parent_end,
    };
    let limit_node = lo.ctx.alloc_node(
        Node::LimitClause,
        Role::Limit,
        init_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::AttachAndUnion { parent });
    lo.driver.push_step(LowerStep::EmitNode(limit_node));
    lo.driver
        .push_step(LowerStep::Query(QueryStep::FinishFetch { limit_node }));
    if let Some(quantity) = fetch.quantity.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: limit_node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(quantity, Role::None)));
    }
}

/// Anchor the leading `FETCH` keyword into `limit_node`'s span.
pub(super) fn finish_fetch(lo: &mut Lowerer<'_, '_, '_>, limit_node: SqlNode) {
    let span = lo.ctx.node_span(limit_node);
    if let SpanLookup::Found(kw_span) =
        lo.ctx
            .scan_prev_keyword(span.start, SqlLabel(KW_FETCH), TokenLookback(4_usize))
    {
        lo.ctx
            .set_span(limit_node, SqlLowerCtx::union_spans(kw_span, span));
    }
}

/// Allocate `Node::WithClause` and push its CTE items onto `lo.driver`.
pub(super) fn enter_with<'a>(lo: &mut Lowerer<'a, '_, '_>, with: &'a With) {
    let span = lo.ctx.raw_span(with.with_token.0.span);
    let with_node = lo.ctx.alloc_node(
        Node::WithClause,
        Role::With,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(with_node));
    for cte in with.cte_tables.iter().rev() {
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterCte { with_node, cte }));
    }
}

/// Allocate `Node::Cte` and schedule lowering of its query body and attachment to `with_node`.
pub(super) fn enter_cte<'a>(lo: &mut Lowerer<'a, '_, '_>, with_node: SqlNode, cte: &'a Cte) {
    let mut span = SqlLowerCtx::union_spans(
        lo.ctx.table_alias_span(&cte.alias),
        lo.ctx.raw_span(cte.closing_paren_token.0.span),
    );
    if let Some(from_ident) = cte.from.as_ref() {
        span = SqlLowerCtx::union_spans(span, lo.ctx.raw_span(from_ident.span));
    }
    let name = lo.ctx.intern_text(SqlSlice(cte.alias.name.value.as_str()));
    let cte_node = lo.ctx.alloc_node(
        Node::Cte,
        Role::None,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: with_node });
    lo.driver.push_step(LowerStep::EmitNode(cte_node));
    lo.driver
        .push_step(LowerStep::AttachAndUnion { parent: cte_node });
    lo.driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
        &cte.query,
        Role::Body,
    )));
}

/// Dispatch one `SetExpr` onto `lo.driver.stack` or push leaf set expressions directly onto `lo.driver.results`.
pub(super) fn enter_set_expr<'a>(lo: &mut Lowerer<'a, '_, '_>, expr: &'a SetExpr, role: Role) {
    match expr {
        SetExpr::SetOperation {
            op,
            set_quantifier,
            left,
            right,
        } => {
            lo.driver
                .push_step(LowerStep::Query(QueryStep::CombineSetOp {
                    op: *op,
                    quantifier: *set_quantifier,
                    role,
                }));
            lo.driver
                .push_step(LowerStep::Query(QueryStep::EnterSetExpr(
                    right,
                    Role::Right,
                )));
            lo.driver
                .push_step(LowerStep::Query(QueryStep::EnterSetExpr(left, Role::Left)));
        }
        SetExpr::Select(select) => enter_select(lo, select, role),
        SetExpr::Query(inner) => {
            lo.driver.push_step(LowerStep::Query(QueryStep::WrapParens));
            lo.driver
                .push_step(LowerStep::Query(QueryStep::EnterQuery(inner, role)));
        }
        SetExpr::Values(values) => enter_values(lo, values, role),
        SetExpr::Insert(stmt)
        | SetExpr::Update(stmt)
        | SetExpr::Delete(stmt)
        | SetExpr::Merge(stmt) => {
            lo.driver
                .push_step(LowerStep::Query(QueryStep::SetTopRole(role)));
            lo.driver.push_step(LowerStep::EnterStatement(stmt));
        }
        SetExpr::Table(table) => {
            let bom = lo.ctx.bom;
            let (span, name) = table.table_name.as_ref().map_or(
                (
                    ByteSpan {
                        start: bom,
                        end: bom,
                    },
                    DecodedRange::Absent,
                ),
                |ident| {
                    (
                        lo.ctx.raw_span(ident.span),
                        lo.ctx.intern_text(SqlSlice(ident.value.as_str())),
                    )
                },
            );
            lo.driver.push_node(lo.ctx.alloc_node(
                Node::TableRef,
                role,
                span,
                NodeOperator::Absent,
                name,
                DecodedRange::Absent,
            ));
        }
    }
}

/// Allocate `Node::Values` and schedule all row expressions onto `lo.driver`.
pub(super) fn enter_values<'a>(lo: &mut Lowerer<'a, '_, '_>, values: &'a Values, role: Role) {
    let bom = lo.ctx.bom;
    let node = lo.ctx.alloc_node(
        Node::Values,
        role,
        ByteSpan {
            start: bom,
            end: bom,
        },
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    lo.driver
        .push_step(LowerStep::Query(QueryStep::FinishValues {
            values_node: node,
            value_keyword: if values.value_keyword {
                ValueKeywordForm::Value
            } else {
                ValueKeywordForm::Values
            },
        }));
    for item in values
        .rows
        .iter()
        .rev()
        .flat_map(|row| row.content.iter().rev())
    {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
    }
}

/// Expand `values_node`'s span to cover its leading `VALUES` keyword and trailing `)`.
pub(super) fn finish_values(
    lo: &mut Lowerer<'_, '_, '_>,
    values_node: SqlNode,
    form: ValueKeywordForm,
) {
    let mut span = lo.ctx.node_span(values_node);
    let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
    if let SpanLookup::Found(close_paren) = lo.ctx.find_next_token(span.end, rparen) {
        span = SqlLowerCtx::union_spans(span, close_paren);
    }
    let kw = match form {
        ValueKeywordForm::Values => SqlLabel(KW_VALUES),
        ValueKeywordForm::Value => SqlLabel(KW_VALUE),
    };
    if let SpanLookup::Found(kw_span) =
        lo.ctx
            .scan_prev_keyword(span.start, kw, TokenLookback(4_usize))
    {
        span = SqlLowerCtx::union_spans(kw_span, span);
    }
    lo.ctx.set_span(values_node, span);
}

/// Expand the span of the top `results` node to include immediately surrounding parentheses.
pub(super) fn wrap_top_parens(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    let node = lo.driver.top_node()?;
    let wrapped = lo.ctx.wrap_parens(lo.ctx.node_span(node));
    lo.ctx.set_span(node, wrapped);
    Ok(())
}

/// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
pub(super) fn combine_set_op(
    lo: &mut Lowerer<'_, '_, '_>,
    op: SetOperator,
    quantifier: SetQuantifier,
    role: Role,
) -> Result<(), LowerError> {
    let right_node = lo.driver.pop_node()?;
    let left_node = lo.driver.pop_node()?;
    let span = SqlLowerCtx::union_spans(lo.ctx.node_span(left_node), lo.ctx.node_span(right_node));
    let name = lo
        .ctx
        .intern_label(lower_query_clauses::set_operation_label(op, quantifier));
    let node = lo.ctx.alloc_node(
        Node::SetOperation,
        role,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, left_node);
    lo.ctx.attach_child(node, right_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Allocate `Node::Select` and push its projection, `FROM`, `WHERE`, `GROUP BY`, and `HAVING` steps.
pub(super) fn enter_select<'a>(lo: &mut Lowerer<'a, '_, '_>, select: &'a Select, role: Role) {
    let sel_tok = lo.ctx.raw_span(select.select_token.0.span);
    let node = lo.ctx.alloc_node(
        Node::Select,
        role,
        sel_tok,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );

    lo.driver.push_step(LowerStep::EmitNode(node));
    for def in select.named_window.iter().rev() {
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterNamedWindow {
                select_node: node,
                def,
            }));
    }
    if let Some(having) = select.having.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::FinishHaving));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            having,
            Role::Condition,
        )));
    }
    let has_group_by = match &select.group_by {
        GroupByExpr::All(_) => true,
        GroupByExpr::Expressions(exprs, _) => !exprs.is_empty(),
    };
    if has_group_by {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterGroupBy(
                &select.group_by,
            )));
    }
    if let Some(selection) = select.selection.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::FinishWhere));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            selection,
            Role::Condition,
        )));
    }
    if !select.from.is_empty() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::From(FromStep::EnterFrom(&select.from)));
    }
    lo.driver
        .push_step(LowerStep::Query(QueryStep::FinishSelectProjection {
            select_node: node,
            sel_tok_end: sel_tok.end,
        }));
    for item in select.projection.iter().rev() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
    }
}

/// Union any trailing projection comma immediately following `select_node`'s projection items.
pub(super) fn finish_select_projection(
    lo: &mut Lowerer<'_, '_, '_>,
    select_node: SqlNode,
    sel_tok_end: Offset,
) {
    let mut last_item_end = sel_tok_end;
    let mut cursor = match lo
        .ctx
        .storage
        .nodes
        .get(schemas::u32_to_usize(select_node.0))
    {
        Some(rec) => rec.first_child,
        None => NodeLink::None,
    };
    while let NodeLink::Node(child) = cursor {
        let Some(rec) = lo.ctx.storage.nodes.get(schemas::u32_to_usize(child.0)) else {
            break;
        };
        last_item_end = last_item_end.max(rec.span.end);
        cursor = rec.next_sibling;
    }
    let comma_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Comma));
    if let SpanLookup::Found(trailing_comma) = lo.ctx.find_next_token(last_item_end, comma_kind) {
        let span = SqlLowerCtx::union_spans(lo.ctx.node_span(select_node), trailing_comma);
        lo.ctx.set_span(select_node, span);
    }
}

/// Schedule lowering of one `SelectItem` onto `lo.driver`.
pub(super) fn enter_select_item<'a>(lo: &mut Lowerer<'a, '_, '_>, item: &'a SelectItem) {
    match item {
        SelectItem::UnnamedExpr(expr) => {
            lo.driver
                .push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                    SelectItemTail::None,
                )));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
        }
        SelectItem::ExprWithAlias { expr, alias } => {
            lo.driver
                .push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                    SelectItemTail::Alias(alias),
                )));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
        }
        SelectItem::ExprWithAliases { expr, aliases } => {
            lo.driver
                .push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                    SelectItemTail::Aliases(aliases),
                )));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
        }
        SelectItem::QualifiedWildcard(kind, opts) => {
            let wildcard_span = lo.ctx.raw_span(opts.wildcard_token.0.span);
            match kind {
                SelectItemQualifiedWildcardKind::ObjectName(obj) => {
                    let span =
                        SqlLowerCtx::union_spans(lo.ctx.object_name_span(obj), wildcard_span);
                    let qualified = lo.ctx.intern_qualified_wildcard(obj);
                    let star = lo.ctx.intern_label(SqlLabel(STAR_TEXT));
                    let wild = lo.ctx.alloc_node(
                        Node::Wildcard,
                        Role::Operand,
                        span,
                        NodeOperator::Absent,
                        star,
                        qualified,
                    );
                    let wrapped = wrap_select_item(lo, wild, NodeLink::None);
                    lo.driver.push_node(wrapped);
                }
                SelectItemQualifiedWildcardKind::Expr(expr) => {
                    lo.driver
                        .push_step(LowerStep::Query(QueryStep::FinishExprWildcardItem {
                            wildcard_span,
                        }));
                    lo.driver
                        .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
                }
            }
        }
        SelectItem::Wildcard(opts) => {
            let span = lo.ctx.raw_span(opts.wildcard_token.0.span);
            let star = lo.ctx.intern_label(SqlLabel(STAR_TEXT));
            let wild = lo.ctx.alloc_node(
                Node::Wildcard,
                Role::Operand,
                span,
                NodeOperator::Absent,
                star,
                DecodedRange::Absent,
            );
            let wrapped = wrap_select_item(lo, wild, NodeLink::None);
            lo.driver.push_node(wrapped);
        }
    }
}

/// Finalize `(expr).*` by placing both the lowered expression and wildcard leaf inside `SelectItem`.
pub(super) fn finish_expr_wildcard_item(
    lo: &mut Lowerer<'_, '_, '_>,
    wildcard_span: ByteSpan,
) -> Result<(), LowerError> {
    let expr_node = lo.driver.pop_node()?;
    let star = lo.ctx.intern_label(SqlLabel(STAR_TEXT));
    let wild = lo.ctx.alloc_node(
        Node::Wildcard,
        Role::None,
        wildcard_span,
        NodeOperator::Absent,
        star,
        DecodedRange::Absent,
    );
    let span = SqlLowerCtx::union_spans(lo.ctx.node_span(expr_node), wildcard_span);
    let item = lo.ctx.alloc_node(
        Node::SelectItem,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(item, expr_node);
    lo.ctx.attach_child(item, wild);
    lo.driver.push_node(item);
    Ok(())
}

/// Pop the lowered operand of a `SelectItem` and wrap it with its optional alias node(s).
pub(super) fn finish_select_item(
    lo: &mut Lowerer<'_, '_, '_>,
    tail: SelectItemTail<'_>,
) -> Result<(), LowerError> {
    let expr_node = lo.driver.pop_node()?;
    let node = match tail {
        SelectItemTail::None => wrap_select_item(lo, expr_node, NodeLink::None),
        SelectItemTail::Alias(alias) => {
            let alias_ident_span = lo.ctx.raw_span(alias.span);
            let alias_span = match lo
                .ctx
                .find_prev_keyword(alias_ident_span.start, SqlLabel(KW_AS))
            {
                SpanLookup::Found(kw_span) => SqlLowerCtx::union_spans(kw_span, alias_ident_span),
                SpanLookup::Absent => alias_ident_span,
            };
            let alias_name = lo.ctx.intern_text(SqlSlice(alias.value.as_str()));
            let alias_node = lo.ctx.alloc_node(
                Node::ColumnAlias,
                Role::Alias,
                alias_span,
                NodeOperator::Absent,
                alias_name,
                DecodedRange::Absent,
            );
            wrap_select_item(lo, expr_node, NodeLink::Node(alias_node))
        }
        SelectItemTail::Aliases(aliases) => {
            let item_node = wrap_select_item(lo, expr_node, NodeLink::None);
            let mut span = lo.ctx.node_span(item_node);
            for alias in aliases {
                let alias_span = lo.ctx.raw_span(alias.span);
                let alias_name = lo.ctx.intern_text(SqlSlice(alias.value.as_str()));
                let alias_node = lo.ctx.alloc_node(
                    Node::ColumnAlias,
                    Role::Alias,
                    alias_span,
                    NodeOperator::Absent,
                    alias_name,
                    DecodedRange::Absent,
                );
                span = SqlLowerCtx::union_spans(span, alias_span);
                lo.ctx.attach_child(item_node, alias_node);
            }
            lo.ctx.set_span(item_node, span);
            item_node
        }
    };
    lo.driver.push_node(node);
    Ok(())
}

/// Allocate a `SelectItem` wrapper around `operand` and an optional `alias`.
pub(super) fn wrap_select_item(
    lo: &mut Lowerer<'_, '_, '_>,
    operand: SqlNode,
    alias: NodeLink,
) -> SqlNode {
    let mut span = lo.ctx.node_span(operand);
    if let NodeLink::Node(alias_node) = alias {
        span = SqlLowerCtx::union_spans(span, lo.ctx.node_span(alias_node));
    }
    let node = lo.ctx.alloc_node(
        Node::SelectItem,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, operand);
    if let NodeLink::Node(alias_node) = alias {
        lo.ctx.attach_child(node, alias_node);
    }
    node
}
