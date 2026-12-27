//! Iterative Query, CTE, `SetExpr`, `SELECT`, and `SelectItem` AST lowering steps.

use super::super::constants::{
    KW_AS, KW_FETCH, KW_VALUE, KW_VALUES, SET_EXCEPT, SET_EXCEPT_ALL, SET_EXCEPT_DISTINCT,
    SET_INTERSECT, SET_INTERSECT_ALL, SET_INTERSECT_DISTINCT, SET_UNION, SET_UNION_ALL,
    SET_UNION_DISTINCT, STAR_TEXT,
};
use super::super::types::{
    DecodedRange, LowerError, NodeLink, SpanLookup, SqlLabel, SqlNode, SqlSlice, TokenLookback,
};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr::ExprStep;
use super::lower_from::FromStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    Cte, Fetch, GroupByExpr, Ident, Query, Select, SelectItem, SelectItemQualifiedWildcardKind,
    SetExpr, SetOperator, SetQuantifier, With,
};

/// Trailing alias metadata attached to a `SelectItem` after its operand expression is lowered.
#[derive(Clone, Copy)]
pub(super) enum SelectItemTail<'a> {
    /// Unnamed projection expression with no alias.
    None,
    /// Single `AS alias` or bare `alias`.
    Alias(&'a Ident),
    /// Multi-alias projection expression.
    Aliases(&'a [Ident]),
}

/// Pending work item for iterative `Query`, `With`, `Cte`, `SetExpr`, `Select`, and `SelectItem` lowering.
#[derive(Clone, Copy)]
pub(super) enum QueryStep<'a> {
    /// Lower a `Query` node under `role` and push its `SqlNode` onto `results`.
    EnterQuery(&'a Query, Role),
    /// Lower a trailing `FETCH` clause and attach it onto `parent`.
    EnterFetch {
        /// Pre-allocated `Node::Query` record.
        parent: SqlNode,
        /// Borrowed `Fetch` AST item.
        fetch: &'a Fetch,
    },
    /// Anchor a `FETCH` clause's leading `FETCH` keyword after its optional quantity lowers.
    FinishFetch {
        /// Pre-allocated `Node::LimitClause` representing `FETCH`.
        limit_node: SqlNode,
    },
    /// Lower a `WITH` clause and push its `SqlNode` onto `results`.
    EnterWith(&'a With),
    /// Lower one `Cte` and attach it to `with_node`.
    EnterCte {
        /// Pre-allocated `Node::WithClause`.
        with_node: SqlNode,
        /// Borrowed `Cte` AST item.
        cte: &'a Cte,
    },
    /// Lower a `SetExpr` subtree under `role` and push its `SqlNode` onto `results`.
    EnterSetExpr(&'a SetExpr, Role),
    /// Anchor the `VALUES` keyword and trailing `)` on a lowered `Node::Values`.
    FinishValues {
        /// Pre-allocated `Node::Values` whose row expressions are already attached.
        values_node: SqlNode,
        /// Whether the singular `VALUE` keyword was used instead of `VALUES`.
        value_keyword: ValueKeywordForm,
    },
    /// Update the field `role` of the top `results` node (used for `SetExpr` DML bodies).
    SetTopRole(Role),
    /// Expand the top `results` node's span to wrap immediately surrounding parentheses.
    WrapParens,
    /// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
    CombineSetOp {
        /// Binary set operator.
        op: SetOperator,
        /// Quantifier (`ALL`, `DISTINCT`, etc.).
        quantifier: SetQuantifier,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Expand `select_node`'s span to cover a trailing projection comma when present.
    FinishSelectProjection {
        /// Pre-allocated `Node::Select` record whose current children are its projection items.
        select_node: SqlNode,
        /// Exclusive end offset of the leading `SELECT` keyword token.
        sel_tok_end: Offset,
    },
    /// Lower one `SelectItem` in a `SELECT` projection list.
    EnterSelectItem(&'a SelectItem),
    /// Wrap a lowered projection operand expression into `Node::SelectItem` with optional aliases.
    FinishSelectItem(SelectItemTail<'a>),
    /// Attach a lowered `expr.*` operand alongside its wildcard leaf inside `Node::SelectItem`.
    FinishExprWildcardItem {
        /// Trailing `.*` wildcard token span.
        wildcard_span: ByteSpan,
    },
}

/// Keyword spelling variant for a SQL `VALUES` / `VALUE` table constructor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueKeywordForm {
    /// Standard plural `VALUES (...)`.
    Values,
    /// MySQL singular `VALUE (...)`.
    Value,
}

/// Execute one iterative query-lowering step on `driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_query<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    step: QueryStep<'a>,
) -> Result<(), LowerError> {
    match step {
        QueryStep::EnterQuery(query, role) => enter_query(ctx, driver, query, role),
        QueryStep::EnterFetch { parent, fetch } => enter_fetch(ctx, driver, parent, fetch),
        QueryStep::FinishFetch { limit_node } => finish_fetch(ctx, limit_node),
        QueryStep::EnterWith(with) => enter_with(ctx, driver, with),
        QueryStep::EnterCte { with_node, cte } => enter_cte(ctx, driver, with_node, cte),
        QueryStep::EnterSetExpr(expr, role) => enter_set_expr(ctx, driver, expr, role),
        QueryStep::FinishValues {
            values_node,
            value_keyword,
        } => finish_values(ctx, values_node, value_keyword),
        QueryStep::SetTopRole(role) => {
            let top = driver.top_node()?;
            ctx.set_field(top, role);
        }
        QueryStep::WrapParens => wrap_top_parens(ctx, driver)?,
        QueryStep::CombineSetOp {
            op,
            quantifier,
            role,
        } => combine_set_op(ctx, driver, op, quantifier, role)?,
        QueryStep::FinishSelectProjection {
            select_node,
            sel_tok_end,
        } => finish_select_projection(ctx, select_node, sel_tok_end),
        QueryStep::EnterSelectItem(item) => enter_select_item(ctx, driver, item),
        QueryStep::FinishSelectItem(tail) => finish_select_item(ctx, driver, tail)?,
        QueryStep::FinishExprWildcardItem { wildcard_span } => {
            finish_expr_wildcard_item(ctx, driver, wildcard_span)?;
        }
    }
    Ok(())
}

/// Allocate `Node::Query` and push its `WITH`, body, `ORDER BY`, and `LIMIT`/`FETCH` steps onto `driver`.
fn enter_query<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    query: &'a Query,
    role: Role,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = ctx.alloc_node(
        Node::Query,
        role,
        empty,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(limit_clause) = query.limit_clause.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::EnterLimit(limit_clause)));
    } else if let Some(fetch) = query.fetch.as_ref() {
        driver.push_step(LowerStep::Query(QueryStep::EnterFetch {
            parent: node,
            fetch,
        }));
    } else {
        // Query has neither LIMIT nor FETCH clause.
    }
    if let Some(order_by) = query.order_by.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::EnterOrderBy(order_by)));
    }
    driver.push_step(LowerStep::AttachAndUnion { parent: node });
    driver.push_step(LowerStep::Query(QueryStep::EnterSetExpr(
        &query.body,
        Role::Body,
    )));
    if let Some(with) = query.with.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Query(QueryStep::EnterWith(with)));
    }
}

/// Allocate `Node::LimitClause` for `FETCH` and schedule its optional quantity expression onto `driver`.
fn enter_fetch<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    parent: SqlNode,
    fetch: &'a Fetch,
) {
    let parent_end = ctx.node_span(parent).end;
    let init_span = ByteSpan {
        start: parent_end,
        end: parent_end,
    };
    let limit_node = ctx.alloc_node(
        Node::LimitClause,
        Role::Limit,
        init_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::AttachAndUnion { parent });
    driver.push_step(LowerStep::EmitNode(limit_node));
    driver.push_step(LowerStep::Query(QueryStep::FinishFetch { limit_node }));
    if let Some(quantity) = fetch.quantity.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: limit_node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(quantity, Role::None)));
    }
}

/// Anchor the leading `FETCH` keyword into `limit_node`'s span.
fn finish_fetch(ctx: &mut LowerCtx<'_>, limit_node: SqlNode) {
    let span = ctx.node_span(limit_node);
    if let SpanLookup::Found(kw_span) =
        ctx.scan_prev_keyword(span.start, SqlLabel(KW_FETCH), TokenLookback(4_usize))
    {
        ctx.set_span(limit_node, LowerCtx::union_spans(kw_span, span));
    }
}

/// Allocate `Node::WithClause` and push its CTE items onto `driver`.
fn enter_with<'a>(ctx: &mut LowerCtx<'_>, driver: &mut LowerDriver<'a>, with: &'a With) {
    let span = ctx.raw_span(with.with_token.0.span);
    let with_node = ctx.alloc_node(
        Node::WithClause,
        Role::With,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(with_node));
    for cte in with.cte_tables.iter().rev() {
        driver.push_step(LowerStep::Query(QueryStep::EnterCte { with_node, cte }));
    }
}

/// Allocate `Node::Cte` and schedule lowering of its query body and attachment to `with_node`.
fn enter_cte<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    with_node: SqlNode,
    cte: &'a Cte,
) {
    let mut span = LowerCtx::union_spans(
        ctx.table_alias_span(&cte.alias),
        ctx.raw_span(cte.closing_paren_token.0.span),
    );
    if let Some(from_ident) = cte.from.as_ref() {
        span = LowerCtx::union_spans(span, ctx.raw_span(from_ident.span));
    }
    let name = ctx.intern_text(SqlSlice(cte.alias.name.value.as_str()));
    let cte_node = ctx.alloc_node(
        Node::Cte,
        Role::None,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::AttachAndUnion { parent: with_node });
    driver.push_step(LowerStep::EmitNode(cte_node));
    driver.push_step(LowerStep::AttachAndUnion { parent: cte_node });
    driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
        &cte.query,
        Role::Body,
    )));
}

/// Dispatch one `SetExpr` onto `driver.stack` or push leaf set expressions directly onto `driver.results`.
fn enter_set_expr<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    expr: &'a SetExpr,
    role: Role,
) {
    match expr {
        SetExpr::SetOperation {
            op,
            set_quantifier,
            left,
            right,
        } => {
            driver.push_step(LowerStep::Query(QueryStep::CombineSetOp {
                op: *op,
                quantifier: *set_quantifier,
                role,
            }));
            driver.push_step(LowerStep::Query(QueryStep::EnterSetExpr(
                right,
                Role::Right,
            )));
            driver.push_step(LowerStep::Query(QueryStep::EnterSetExpr(left, Role::Left)));
        }
        SetExpr::Select(select) => enter_select(ctx, driver, select, role),
        SetExpr::Query(inner) => {
            driver.push_step(LowerStep::Query(QueryStep::WrapParens));
            driver.push_step(LowerStep::Query(QueryStep::EnterQuery(inner, role)));
        }
        SetExpr::Values(values) => {
            let empty = ByteSpan {
                start: ctx.bom,
                end: ctx.bom,
            };
            let node = ctx.alloc_node(
                Node::Values,
                role,
                empty,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            let value_keyword = if values.value_keyword {
                ValueKeywordForm::Value
            } else {
                ValueKeywordForm::Values
            };
            driver.push_step(LowerStep::EmitNode(node));
            driver.push_step(LowerStep::Query(QueryStep::FinishValues {
                values_node: node,
                value_keyword,
            }));
            for item in values
                .rows
                .iter()
                .rev()
                .flat_map(|row| row.content.iter().rev())
            {
                driver.push_step(LowerStep::AttachAndUnion { parent: node });
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
            }
        }
        SetExpr::Insert(stmt)
        | SetExpr::Update(stmt)
        | SetExpr::Delete(stmt)
        | SetExpr::Merge(stmt) => {
            driver.push_step(LowerStep::Query(QueryStep::SetTopRole(role)));
            driver.push_step(LowerStep::EnterStatement(stmt));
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
            driver.push_node(ctx.alloc_node(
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

/// Expand `values_node`'s span to cover its leading `VALUES` keyword and trailing `)`.
fn finish_values(ctx: &mut LowerCtx<'_>, values_node: SqlNode, form: ValueKeywordForm) {
    let mut span = ctx.node_span(values_node);
    let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
    if let SpanLookup::Found(close_paren) = ctx.find_next_token(span.end, rparen) {
        span = LowerCtx::union_spans(span, close_paren);
    }
    let kw = match form {
        ValueKeywordForm::Values => SqlLabel(KW_VALUES),
        ValueKeywordForm::Value => SqlLabel(KW_VALUE),
    };
    if let SpanLookup::Found(kw_span) =
        ctx.scan_prev_keyword(span.start, kw, TokenLookback(4_usize))
    {
        span = LowerCtx::union_spans(kw_span, span);
    }
    ctx.set_span(values_node, span);
}

/// Expand the span of the top `results` node to include immediately surrounding parentheses.
fn wrap_top_parens(ctx: &mut LowerCtx<'_>, driver: &LowerDriver<'_>) -> Result<(), LowerError> {
    let node = driver.top_node()?;
    let wrapped = ctx.wrap_parens(ctx.node_span(node));
    ctx.set_span(node, wrapped);
    Ok(())
}

/// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
fn combine_set_op(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    op: SetOperator,
    quantifier: SetQuantifier,
    role: Role,
) -> Result<(), LowerError> {
    let right_node = driver.pop_node()?;
    let left_node = driver.pop_node()?;
    let span = LowerCtx::union_spans(ctx.node_span(left_node), ctx.node_span(right_node));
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
    driver.push_node(node);
    Ok(())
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

/// Allocate `Node::Select` and push its projection, `FROM`, `WHERE`, `GROUP BY`, and `HAVING` steps.
fn enter_select<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    select: &'a Select,
    role: Role,
) {
    let sel_tok = ctx.raw_span(select.select_token.0.span);
    let node = ctx.alloc_node(
        Node::Select,
        role,
        sel_tok,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );

    driver.push_step(LowerStep::EmitNode(node));
    if let Some(having) = select.having.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::FinishHaving));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            having,
            Role::Condition,
        )));
    }
    let has_group_by = match &select.group_by {
        GroupByExpr::All(_) => true,
        GroupByExpr::Expressions(exprs, _) => !exprs.is_empty(),
    };
    if has_group_by {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::EnterGroupBy(
            &select.group_by,
        )));
    }
    if let Some(selection) = select.selection.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::FinishWhere));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            selection,
            Role::Condition,
        )));
    }
    if !select.from.is_empty() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::From(FromStep::EnterFrom(&select.from)));
    }
    driver.push_step(LowerStep::Query(QueryStep::FinishSelectProjection {
        select_node: node,
        sel_tok_end: sel_tok.end,
    }));
    for item in select.projection.iter().rev() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
    }
}

/// Union any trailing projection comma immediately following `select_node`'s projection items.
fn finish_select_projection(ctx: &mut LowerCtx<'_>, select_node: SqlNode, sel_tok_end: Offset) {
    let mut last_item_end = sel_tok_end;
    let mut cursor = ctx
        .storage
        .nodes
        .get(usize::try_from(select_node.0).unwrap_or(usize::MAX))
        .map_or(NodeLink::None, |rec| rec.first_child);
    while let NodeLink::Node(child) = cursor {
        let Some(rec) = ctx
            .storage
            .nodes
            .get(usize::try_from(child.0).unwrap_or(usize::MAX))
        else {
            break;
        };
        last_item_end = last_item_end.max(rec.span.end);
        cursor = rec.next_sibling;
    }
    let comma_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Comma));
    if let SpanLookup::Found(trailing_comma) = ctx.find_next_token(last_item_end, comma_kind) {
        let span = LowerCtx::union_spans(ctx.node_span(select_node), trailing_comma);
        ctx.set_span(select_node, span);
    }
}

/// Schedule lowering of one `SelectItem` onto `driver`.
fn enter_select_item<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    item: &'a SelectItem,
) {
    match item {
        SelectItem::UnnamedExpr(expr) => {
            driver.push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                SelectItemTail::None,
            )));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
        }
        SelectItem::ExprWithAlias { expr, alias } => {
            driver.push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                SelectItemTail::Alias(alias),
            )));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
        }
        SelectItem::ExprWithAliases { expr, aliases } => {
            driver.push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                SelectItemTail::Aliases(aliases),
            )));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
        }
        SelectItem::QualifiedWildcard(kind, opts) => {
            let wildcard_span = ctx.raw_span(opts.wildcard_token.0.span);
            match kind {
                SelectItemQualifiedWildcardKind::ObjectName(obj) => {
                    let span = LowerCtx::union_spans(ctx.object_name_span(obj), wildcard_span);
                    let qualified = ctx.intern_qualified_wildcard(obj);
                    let star = ctx.intern_label(SqlLabel(STAR_TEXT));
                    let wild = ctx.alloc_node(
                        Node::Wildcard,
                        Role::Operand,
                        span,
                        NodeOperator::Absent,
                        star,
                        qualified,
                    );
                    driver.push_node(wrap_select_item(ctx, wild, NodeLink::None));
                }
                SelectItemQualifiedWildcardKind::Expr(expr) => {
                    driver.push_step(LowerStep::Query(QueryStep::FinishExprWildcardItem {
                        wildcard_span,
                    }));
                    driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
                }
            }
        }
        SelectItem::Wildcard(opts) => {
            let span = ctx.raw_span(opts.wildcard_token.0.span);
            let star = ctx.intern_label(SqlLabel(STAR_TEXT));
            let wild = ctx.alloc_node(
                Node::Wildcard,
                Role::Operand,
                span,
                NodeOperator::Absent,
                star,
                DecodedRange::Absent,
            );
            driver.push_node(wrap_select_item(ctx, wild, NodeLink::None));
        }
    }
}

/// Finalize `(expr).*` by placing both the lowered expression and wildcard leaf inside `SelectItem`.
fn finish_expr_wildcard_item(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    wildcard_span: ByteSpan,
) -> Result<(), LowerError> {
    let expr_node = driver.pop_node()?;
    let star = ctx.intern_label(SqlLabel(STAR_TEXT));
    let wild = ctx.alloc_node(
        Node::Wildcard,
        Role::None,
        wildcard_span,
        NodeOperator::Absent,
        star,
        DecodedRange::Absent,
    );
    let span = LowerCtx::union_spans(ctx.node_span(expr_node), wildcard_span);
    let item = ctx.alloc_node(
        Node::SelectItem,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(item, expr_node);
    ctx.attach_child(item, wild);
    driver.push_node(item);
    Ok(())
}

/// Pop the lowered operand of a `SelectItem` and wrap it with its optional alias node(s).
fn finish_select_item(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    tail: SelectItemTail<'_>,
) -> Result<(), LowerError> {
    let expr_node = driver.pop_node()?;
    let node = match tail {
        SelectItemTail::None => wrap_select_item(ctx, expr_node, NodeLink::None),
        SelectItemTail::Alias(alias) => {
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
        SelectItemTail::Aliases(aliases) => {
            let item_node = wrap_select_item(ctx, expr_node, NodeLink::None);
            let mut span = ctx.node_span(item_node);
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
                ctx.attach_child(item_node, alias_node);
            }
            ctx.set_span(item_node, span);
            item_node
        }
    };
    driver.push_node(node);
    Ok(())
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
