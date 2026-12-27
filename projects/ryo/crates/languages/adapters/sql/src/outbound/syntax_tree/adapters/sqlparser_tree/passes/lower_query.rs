//! Query, CTE, SELECT, GROUP BY, HAVING, ORDER BY, and LIMIT AST lowering.

use super::super::constants::{
    KW_AS, KW_HAVING, SET_EXCEPT, SET_EXCEPT_ALL, SET_EXCEPT_DISTINCT, SET_INTERSECT,
    SET_INTERSECT_ALL, SET_INTERSECT_DISTINCT, SET_UNION, SET_UNION_ALL, SET_UNION_DISTINCT,
    STAR_TEXT,
};
use super::super::types::{DecodedRange, NodeLink, SpanLookup, SqlLabel, SqlNode, SqlSlice};
use super::builder::{LowerCtx, QueryBridge};
use super::{lower_expr, lower_from, lower_query_clauses};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    Cte, Expr, OrderByExpr, Query, Select, SelectItem, SelectItemQualifiedWildcardKind, SetExpr,
    SetOperator, SetQuantifier, Spanned as _, TableWithJoins, Values, With,
};

/// Zero-sized bridge type wiring query lowering back into `lower_expr` and `lower_from`.
pub(super) struct QueryLowerer;

impl QueryBridge for QueryLowerer {
    fn lower_query(ctx: &mut LowerCtx<'_>, query: &Query, role: Role) -> SqlNode {
        build_query(ctx, query, role)
    }

    fn lower_order_by_list(ctx: &mut LowerCtx<'_>, exprs: &[OrderByExpr]) -> SqlNode {
        lower_query_clauses::build_order_by_list::<Self>(ctx, exprs)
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
    lower_query_clauses::lower_where_clause::<QueryLowerer>(ctx, expr)
}

/// Lower a SQL `Query` (including optional `WITH`, body, `ORDER BY`, `LIMIT`).
pub(super) fn lower_query(ctx: &mut LowerCtx<'_>, query: &Query, role: Role) -> SqlNode {
    build_query(ctx, query, role)
}

/// Pending work item for iterative `Query`, `With`, `Cte`, and `SetExpr` lowering.
enum QueryStep<'a> {
    /// Lower a `Query` node under `role` and push its `SqlNode` onto `results`.
    EnterQuery(&'a Query, Role),
    /// Pop a lowered child from `results`, union its span into `parent`, and attach it.
    AttachChild {
        /// Pre-allocated parent node receiving the lowered child.
        parent: SqlNode,
    },
    /// Attach trailing `ORDER BY`, `LIMIT`, and `FETCH` clauses onto `node` and emit it.
    FinishQuery {
        /// Pre-allocated `Node::Query` record.
        node: SqlNode,
        /// Borrowed source `Query` for trailing clauses.
        query: &'a Query,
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
    /// Push a pre-allocated node onto `results` once all its children have been attached.
    EmitNode(SqlNode),
    /// Lower a `SetExpr` subtree under `role` and push its `SqlNode` onto `results`.
    EnterSetExpr(&'a SetExpr, Role),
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
}

/// Core iterative implementation lowering a SQL `Query` into a `Node::Query` subtree.
fn build_query(ctx: &mut LowerCtx<'_>, root_query: &Query, root_role: Role) -> SqlNode {
    let mut stack = vec![QueryStep::EnterQuery(root_query, root_role)];
    let mut results: Vec<SqlNode> = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            QueryStep::EnterQuery(query, role) => enter_query(ctx, &mut stack, query, role),
            QueryStep::AttachChild { parent } => attach_and_union(ctx, parent, &mut results),
            QueryStep::FinishQuery { node, query } => {
                finish_query_clauses(ctx, node, query);
                results.push(node);
            }
            QueryStep::EnterWith(with) => enter_with(ctx, &mut stack, with),
            QueryStep::EnterCte { with_node, cte } => enter_cte(ctx, &mut stack, with_node, cte),
            QueryStep::EmitNode(node) => results.push(node),
            QueryStep::EnterSetExpr(expr, role) => {
                enter_set_expr(ctx, &mut stack, &mut results, expr, role);
            }
            QueryStep::WrapParens => wrap_top_parens(ctx, &mut results),
            QueryStep::CombineSetOp {
                op,
                quantifier,
                role,
            } => combine_set_op(ctx, &mut results, op, quantifier, role),
        }
    }
    results.pop().unwrap_or(SqlNode(0_u32))
}

/// Allocate `Node::Query` and push its `WITH`, body, and trailing-clause steps onto `stack`.
fn enter_query<'a>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<QueryStep<'a>>,
    query: &'a Query,
    role: Role,
) {
    let span = ctx.raw_span(query.span());
    let node = ctx.alloc_node(
        Node::Query,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    stack.push(QueryStep::FinishQuery { node, query });
    stack.push(QueryStep::AttachChild { parent: node });
    stack.push(QueryStep::EnterSetExpr(&query.body, Role::Body));
    if let Some(with) = query.with.as_ref() {
        stack.push(QueryStep::AttachChild { parent: node });
        stack.push(QueryStep::EnterWith(with));
    }
}

/// Pop one lowered child from `results`, union its span into `parent`, and attach it.
fn attach_and_union(ctx: &mut LowerCtx<'_>, parent: SqlNode, results: &mut Vec<SqlNode>) {
    let Some(child) = results.pop() else {
        return;
    };
    let span = LowerCtx::union_spans(ctx.node_span(parent), ctx.node_span(child));
    ctx.set_span(parent, span);
    ctx.attach_child(parent, child);
}

/// Lower trailing `ORDER BY`, `LIMIT`, and `FETCH` clauses onto `node`.
fn finish_query_clauses(ctx: &mut LowerCtx<'_>, node: SqlNode, query: &Query) {
    let mut span = ctx.node_span(node);
    if let Some(order_by) = query.order_by.as_ref() {
        let order_node = lower_query_clauses::lower_order_by::<QueryLowerer>(ctx, order_by);
        span = LowerCtx::union_spans(span, ctx.node_span(order_node));
        ctx.attach_child(node, order_node);
    }

    if let Some(limit_clause) = query.limit_clause.as_ref() {
        let limit_node = lower_query_clauses::lower_limit_clause::<QueryLowerer>(ctx, limit_clause);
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
}

/// Allocate `Node::WithClause` and push its CTE items onto `stack`.
fn enter_with<'a>(ctx: &mut LowerCtx<'_>, stack: &mut Vec<QueryStep<'a>>, with: &'a With) {
    let span = LowerCtx::union_spans(
        ctx.raw_span(with.with_token.0.span),
        ctx.raw_span(with.span()),
    );
    let with_node = ctx.alloc_node(
        Node::WithClause,
        Role::With,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    stack.push(QueryStep::EmitNode(with_node));
    for cte in with.cte_tables.iter().rev() {
        stack.push(QueryStep::EnterCte { with_node, cte });
    }
}

/// Allocate `Node::Cte` and schedule lowering of its query body and attachment to `with_node`.
fn enter_cte<'a>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<QueryStep<'a>>,
    with_node: SqlNode,
    cte: &'a Cte,
) {
    let span = LowerCtx::union_spans(
        ctx.raw_span(cte.span()),
        ctx.raw_span(cte.closing_paren_token.0.span),
    );
    let name = ctx.intern_text(SqlSlice(cte.alias.name.value.as_str()));
    let cte_node = ctx.alloc_node(
        Node::Cte,
        Role::None,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    stack.push(QueryStep::AttachChild { parent: with_node });
    stack.push(QueryStep::EmitNode(cte_node));
    stack.push(QueryStep::AttachChild { parent: cte_node });
    stack.push(QueryStep::EnterQuery(&cte.query, Role::Body));
}

/// Dispatch one `SetExpr` onto `stack` or lower leaf set expressions directly onto `results`.
fn enter_set_expr<'a>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<QueryStep<'a>>,
    results: &mut Vec<SqlNode>,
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
            stack.push(QueryStep::CombineSetOp {
                op: *op,
                quantifier: *set_quantifier,
                role,
            });
            stack.push(QueryStep::EnterSetExpr(right, Role::Right));
            stack.push(QueryStep::EnterSetExpr(left, Role::Left));
        }
        SetExpr::Select(select) => results.push(lower_select(ctx, select, role)),
        SetExpr::Query(inner) => {
            stack.push(QueryStep::WrapParens);
            stack.push(QueryStep::EnterQuery(inner, role));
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
    }
}

/// Expand the span of the top `results` node to include immediately surrounding parentheses.
fn wrap_top_parens(ctx: &mut LowerCtx<'_>, results: &mut [SqlNode]) {
    let Some(&node) = results.last() else {
        return;
    };
    let wrapped = ctx.wrap_parens(ctx.node_span(node));
    ctx.set_span(node, wrapped);
}

/// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
fn combine_set_op(
    ctx: &mut LowerCtx<'_>,
    results: &mut Vec<SqlNode>,
    op: SetOperator,
    quantifier: SetQuantifier,
    role: Role,
) {
    let Some(right_node) = results.pop() else {
        return;
    };
    let Some(left_node) = results.pop() else {
        results.push(right_node);
        return;
    };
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
    results.push(node);
}

/// Lower a `VALUES (...)` row list into a `Node::Values` production.
fn lower_values(ctx: &mut LowerCtx<'_>, values: &Values, role: Role) -> SqlNode {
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

    if let NodeLink::Node(group_node) =
        lower_query_clauses::lower_group_by::<QueryLowerer>(ctx, &select.group_by)
    {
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
