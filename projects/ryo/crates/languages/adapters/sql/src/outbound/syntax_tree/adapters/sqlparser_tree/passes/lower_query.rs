//! Iterative Query, CTE, `SetExpr`, `SELECT`, and `SelectItem` AST lowering steps.

use super::super::constants::{KW_AS, KW_FETCH, KW_VALUE, KW_VALUES, STAR_TEXT};
use super::super::types::{
    DecodedRange, LowerError, NodeLink, SpanLookup, SqlLabel, SqlNode, SqlSlice, TokenLookback,
};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr::ExprStep;
use super::lower_from::FromStep;
use super::lower_query_clauses::{ClauseStep, set_operation_label};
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
    /// Lower a standalone `Select` subtree under `role` and push its `SqlNode` onto `results`.
    EnterSelect(&'a Select, Role),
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

/// Execute one iterative query-lowering step on `lo.driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_query<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    step: QueryStep<'a>,
) -> Result<(), LowerError> {
    match step {
        QueryStep::EnterQuery(query, role) => QueryLower(lo).enter_query(query, role),
        QueryStep::EnterFetch { parent, fetch } => QueryLower(lo).enter_fetch(parent, fetch),
        QueryStep::FinishFetch { limit_node } => QueryLower(lo).finish_fetch(limit_node),
        QueryStep::EnterWith(with) => QueryLower(lo).enter_with(with),
        QueryStep::EnterCte { with_node, cte } => QueryLower(lo).enter_cte(with_node, cte),
        QueryStep::EnterSetExpr(expr, role) => QueryLower(lo).enter_set_expr(expr, role),
        QueryStep::EnterSelect(select, role) => QueryLower(lo).enter_select(select, role),
        QueryStep::FinishValues {
            values_node,
            value_keyword,
        } => QueryLower(lo).finish_values(values_node, value_keyword),
        QueryStep::SetTopRole(role) => {
            let top = lo.driver.top_node()?;
            lo.ctx.set_field(top, role);
        }
        QueryStep::WrapParens => QueryLower(lo).wrap_top_parens()?,
        QueryStep::CombineSetOp {
            op,
            quantifier,
            role,
        } => QueryLower(lo).combine_set_op(op, quantifier, role)?,
        QueryStep::FinishSelectProjection {
            select_node,
            sel_tok_end,
        } => QueryLower(lo).finish_select_projection(select_node, sel_tok_end),
        QueryStep::EnterSelectItem(item) => QueryLower(lo).enter_select_item(item),
        QueryStep::FinishSelectItem(tail) => QueryLower(lo).finish_select_item(tail)?,
        QueryStep::FinishExprWildcardItem { wildcard_span } => {
            QueryLower(lo).finish_expr_wildcard_item(wildcard_span)?;
        }
    }
    Ok(())
}

/// Module-local query lowering cursor wrapping `Lowerer`.
struct QueryLower<'b, 'a, 'ctx, 'src>(&'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> QueryLower<'_, 'a, '_, '_> {
    /// Allocate `Node::Query` and push its `WITH`, body, `ORDER BY`, and `LIMIT`/`FETCH` steps onto `self.0.driver`.
    fn enter_query(&mut self, query: &'a Query, role: Role) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.0.ctx.alloc_node(
            Node::Query,
            role,
            empty,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let Some(limit_clause) = query.limit_clause.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterLimit(limit_clause)));
        } else if let Some(fetch) = query.fetch.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterFetch {
                    parent: node,
                    fetch,
                }));
        } else {
            // Query has neither LIMIT nor FETCH clause.
        }
        if let Some(order_by) = query.order_by.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterOrderBy(order_by)));
        }
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        self.0
            .driver
            .push_step(LowerStep::Query(QueryStep::EnterSetExpr(
                &query.body,
                Role::Body,
            )));
        if let Some(with) = query.with.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterWith(with)));
        }
    }

    /// Allocate `Node::LimitClause` for `FETCH` and schedule its optional quantity expression onto `self.0.driver`.
    fn enter_fetch(&mut self, parent: SqlNode, fetch: &'a Fetch) {
        let parent_end = self.0.ctx.node_span(parent).end;
        let init_span = ByteSpan {
            start: parent_end,
            end: parent_end,
        };
        let limit_node = self.0.ctx.alloc_node(
            Node::LimitClause,
            Role::Limit,
            init_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent });
        self.0.driver.push_step(LowerStep::EmitNode(limit_node));
        self.0
            .driver
            .push_step(LowerStep::Query(QueryStep::FinishFetch { limit_node }));
        if let Some(quantity) = fetch.quantity.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: limit_node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(quantity, Role::None)));
        }
    }

    /// Anchor the leading `FETCH` keyword into `limit_node`'s span.
    fn finish_fetch(&mut self, limit_node: SqlNode) {
        let span = self.0.ctx.node_span(limit_node);
        if let SpanLookup::Found(kw_span) =
            self.0
                .ctx
                .scan_prev_keyword(span.start, SqlLabel(KW_FETCH), TokenLookback(4_usize))
        {
            self.0
                .ctx
                .set_span(limit_node, LowerCtx::union_spans(kw_span, span));
        }
    }

    /// Allocate `Node::WithClause` and push its CTE items onto `self.0.driver`.
    fn enter_with(&mut self, with: &'a With) {
        let span = self.0.ctx.raw_span(with.with_token.0.span);
        let with_node = self.0.ctx.alloc_node(
            Node::WithClause,
            Role::With,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(with_node));
        for cte in with.cte_tables.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterCte { with_node, cte }));
        }
    }

    /// Allocate `Node::Cte` and schedule lowering of its query body and attachment to `with_node`.
    fn enter_cte(&mut self, with_node: SqlNode, cte: &'a Cte) {
        let mut span = LowerCtx::union_spans(
            self.0.ctx.table_alias_span(&cte.alias),
            self.0.ctx.raw_span(cte.closing_paren_token.0.span),
        );
        if let Some(from_ident) = cte.from.as_ref() {
            span = LowerCtx::union_spans(span, self.0.ctx.raw_span(from_ident.span));
        }
        let name = self
            .0
            .ctx
            .intern_text(SqlSlice(cte.alias.name.value.as_str()));
        let cte_node = self.0.ctx.alloc_node(
            Node::Cte,
            Role::None,
            span,
            NodeOperator::Absent,
            name,
            DecodedRange::Absent,
        );
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: with_node });
        self.0.driver.push_step(LowerStep::EmitNode(cte_node));
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent: cte_node });
        self.0
            .driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                &cte.query,
                Role::Body,
            )));
    }

    /// Dispatch one `SetExpr` onto `self.0.driver.stack` or push leaf set expressions directly onto `self.0.driver.results`.
    fn enter_set_expr(&mut self, expr: &'a SetExpr, role: Role) {
        match expr {
            SetExpr::SetOperation {
                op,
                set_quantifier,
                left,
                right,
            } => {
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::CombineSetOp {
                        op: *op,
                        quantifier: *set_quantifier,
                        role,
                    }));
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterSetExpr(
                        right,
                        Role::Right,
                    )));
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterSetExpr(left, Role::Left)));
            }
            SetExpr::Select(select) => self.enter_select(select, role),
            SetExpr::Query(inner) => {
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::WrapParens));
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterQuery(inner, role)));
            }
            SetExpr::Values(values) => self.enter_values(values, role),
            SetExpr::Insert(stmt)
            | SetExpr::Update(stmt)
            | SetExpr::Delete(stmt)
            | SetExpr::Merge(stmt) => {
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::SetTopRole(role)));
                self.0.driver.push_step(LowerStep::EnterStatement(stmt));
            }
            SetExpr::Table(table) => {
                let bom = self.0.ctx.bom;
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
                            self.0.ctx.raw_span(ident.span),
                            self.0.ctx.intern_text(SqlSlice(ident.value.as_str())),
                        )
                    },
                );
                self.0.driver.push_node(self.0.ctx.alloc_node(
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

    /// Allocate `Node::Values` and schedule all row expressions onto `self.0.driver`.
    fn enter_values(&mut self, values: &'a sqlparser::ast::Values, role: Role) {
        let bom = self.0.ctx.bom;
        let node = self.0.ctx.alloc_node(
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
        self.0.driver.push_step(LowerStep::EmitNode(node));
        self.0
            .driver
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
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
        }
    }

    /// Expand `values_node`'s span to cover its leading `VALUES` keyword and trailing `)`.
    fn finish_values(&mut self, values_node: SqlNode, form: ValueKeywordForm) {
        let mut span = self.0.ctx.node_span(values_node);
        let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
        if let SpanLookup::Found(close_paren) = self.0.ctx.find_next_token(span.end, rparen) {
            span = LowerCtx::union_spans(span, close_paren);
        }
        let kw = match form {
            ValueKeywordForm::Values => SqlLabel(KW_VALUES),
            ValueKeywordForm::Value => SqlLabel(KW_VALUE),
        };
        if let SpanLookup::Found(kw_span) =
            self.0
                .ctx
                .scan_prev_keyword(span.start, kw, TokenLookback(4_usize))
        {
            span = LowerCtx::union_spans(kw_span, span);
        }
        self.0.ctx.set_span(values_node, span);
    }

    /// Expand the span of the top `results` node to include immediately surrounding parentheses.
    fn wrap_top_parens(&mut self) -> Result<(), LowerError> {
        let node = self.0.driver.top_node()?;
        let wrapped = self.0.ctx.wrap_parens(self.0.ctx.node_span(node));
        self.0.ctx.set_span(node, wrapped);
        Ok(())
    }

    /// Combine the two lowered child nodes on `results` into a `Node::SetOperation`.
    fn combine_set_op(
        &mut self,
        op: SetOperator,
        quantifier: SetQuantifier,
        role: Role,
    ) -> Result<(), LowerError> {
        let right_node = self.0.driver.pop_node()?;
        let left_node = self.0.driver.pop_node()?;
        let span = LowerCtx::union_spans(
            self.0.ctx.node_span(left_node),
            self.0.ctx.node_span(right_node),
        );
        let name = self.0.ctx.intern_label(set_operation_label(op, quantifier));
        let node = self.0.ctx.alloc_node(
            Node::SetOperation,
            role,
            span,
            NodeOperator::Absent,
            name,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, left_node);
        self.0.ctx.attach_child(node, right_node);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Allocate `Node::Select` and push its projection, `FROM`, `WHERE`, `GROUP BY`, and `HAVING` steps.
    fn enter_select(&mut self, select: &'a Select, role: Role) {
        let sel_tok = self.0.ctx.raw_span(select.select_token.0.span);
        let node = self.0.ctx.alloc_node(
            Node::Select,
            role,
            sel_tok,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );

        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let Some(having) = select.having.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::FinishHaving));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                having,
                Role::Condition,
            )));
        }
        let has_group_by = match &select.group_by {
            GroupByExpr::All(_) => true,
            GroupByExpr::Expressions(exprs, _) => !exprs.is_empty(),
        };
        if has_group_by {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterGroupBy(
                    &select.group_by,
                )));
        }
        if let Some(selection) = select.selection.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::FinishWhere));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                selection,
                Role::Condition,
            )));
        }
        if !select.from.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::From(FromStep::EnterFrom(&select.from)));
        }
        self.0
            .driver
            .push_step(LowerStep::Query(QueryStep::FinishSelectProjection {
                select_node: node,
                sel_tok_end: sel_tok.end,
            }));
        for item in select.projection.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Query(QueryStep::EnterSelectItem(item)));
        }
    }

    /// Union any trailing projection comma immediately following `select_node`'s projection items.
    fn finish_select_projection(&mut self, select_node: SqlNode, sel_tok_end: Offset) {
        let mut last_item_end = sel_tok_end;
        let mut cursor = self
            .0
            .ctx
            .storage
            .nodes
            .get(usize::try_from(select_node.0).unwrap_or(usize::MAX))
            .map_or(NodeLink::None, |rec| rec.first_child);
        while let NodeLink::Node(child) = cursor {
            let Some(rec) = self
                .0
                .ctx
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
        if let SpanLookup::Found(trailing_comma) =
            self.0.ctx.find_next_token(last_item_end, comma_kind)
        {
            let span = LowerCtx::union_spans(self.0.ctx.node_span(select_node), trailing_comma);
            self.0.ctx.set_span(select_node, span);
        }
    }

    /// Schedule lowering of one `SelectItem` onto `self.0.driver`.
    fn enter_select_item(&mut self, item: &'a SelectItem) {
        match item {
            SelectItem::UnnamedExpr(expr) => {
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                        SelectItemTail::None,
                    )));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
            }
            SelectItem::ExprWithAlias { expr, alias } => {
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                        SelectItemTail::Alias(alias),
                    )));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
            }
            SelectItem::ExprWithAliases { expr, aliases } => {
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::FinishSelectItem(
                        SelectItemTail::Aliases(aliases),
                    )));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
            }
            SelectItem::QualifiedWildcard(kind, opts) => {
                let wildcard_span = self.0.ctx.raw_span(opts.wildcard_token.0.span);
                match kind {
                    SelectItemQualifiedWildcardKind::ObjectName(obj) => {
                        let span =
                            LowerCtx::union_spans(self.0.ctx.object_name_span(obj), wildcard_span);
                        let qualified = self.0.ctx.intern_qualified_wildcard(obj);
                        let star = self.0.ctx.intern_label(SqlLabel(STAR_TEXT));
                        let wild = self.0.ctx.alloc_node(
                            Node::Wildcard,
                            Role::Operand,
                            span,
                            NodeOperator::Absent,
                            star,
                            qualified,
                        );
                        let wrapped = self.wrap_select_item(wild, NodeLink::None);
                        self.0.driver.push_node(wrapped);
                    }
                    SelectItemQualifiedWildcardKind::Expr(expr) => {
                        self.0.driver.push_step(LowerStep::Query(
                            QueryStep::FinishExprWildcardItem { wildcard_span },
                        ));
                        self.0
                            .driver
                            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Operand)));
                    }
                }
            }
            SelectItem::Wildcard(opts) => {
                let span = self.0.ctx.raw_span(opts.wildcard_token.0.span);
                let star = self.0.ctx.intern_label(SqlLabel(STAR_TEXT));
                let wild = self.0.ctx.alloc_node(
                    Node::Wildcard,
                    Role::Operand,
                    span,
                    NodeOperator::Absent,
                    star,
                    DecodedRange::Absent,
                );
                let wrapped = self.wrap_select_item(wild, NodeLink::None);
                self.0.driver.push_node(wrapped);
            }
        }
    }

    /// Finalize `(expr).*` by placing both the lowered expression and wildcard leaf inside `SelectItem`.
    fn finish_expr_wildcard_item(&mut self, wildcard_span: ByteSpan) -> Result<(), LowerError> {
        let expr_node = self.0.driver.pop_node()?;
        let star = self.0.ctx.intern_label(SqlLabel(STAR_TEXT));
        let wild = self.0.ctx.alloc_node(
            Node::Wildcard,
            Role::None,
            wildcard_span,
            NodeOperator::Absent,
            star,
            DecodedRange::Absent,
        );
        let span = LowerCtx::union_spans(self.0.ctx.node_span(expr_node), wildcard_span);
        let item = self.0.ctx.alloc_node(
            Node::SelectItem,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(item, expr_node);
        self.0.ctx.attach_child(item, wild);
        self.0.driver.push_node(item);
        Ok(())
    }

    /// Pop the lowered operand of a `SelectItem` and wrap it with its optional alias node(s).
    fn finish_select_item(&mut self, tail: SelectItemTail<'_>) -> Result<(), LowerError> {
        let expr_node = self.0.driver.pop_node()?;
        let node = match tail {
            SelectItemTail::None => self.wrap_select_item(expr_node, NodeLink::None),
            SelectItemTail::Alias(alias) => {
                let alias_ident_span = self.0.ctx.raw_span(alias.span);
                let alias_span = match self
                    .0
                    .ctx
                    .find_prev_keyword(alias_ident_span.start, SqlLabel(KW_AS))
                {
                    SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, alias_ident_span),
                    SpanLookup::Absent => alias_ident_span,
                };
                let alias_name = self.0.ctx.intern_text(SqlSlice(alias.value.as_str()));
                let alias_node = self.0.ctx.alloc_node(
                    Node::ColumnAlias,
                    Role::Alias,
                    alias_span,
                    NodeOperator::Absent,
                    alias_name,
                    DecodedRange::Absent,
                );
                self.wrap_select_item(expr_node, NodeLink::Node(alias_node))
            }
            SelectItemTail::Aliases(aliases) => {
                let item_node = self.wrap_select_item(expr_node, NodeLink::None);
                let mut span = self.0.ctx.node_span(item_node);
                for alias in aliases {
                    let alias_span = self.0.ctx.raw_span(alias.span);
                    let alias_name = self.0.ctx.intern_text(SqlSlice(alias.value.as_str()));
                    let alias_node = self.0.ctx.alloc_node(
                        Node::ColumnAlias,
                        Role::Alias,
                        alias_span,
                        NodeOperator::Absent,
                        alias_name,
                        DecodedRange::Absent,
                    );
                    span = LowerCtx::union_spans(span, alias_span);
                    self.0.ctx.attach_child(item_node, alias_node);
                }
                self.0.ctx.set_span(item_node, span);
                item_node
            }
        };
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Allocate a `SelectItem` wrapper around `operand` and an optional `alias`.
    fn wrap_select_item(&mut self, operand: SqlNode, alias: NodeLink) -> SqlNode {
        let mut span = self.0.ctx.node_span(operand);
        if let NodeLink::Node(alias_node) = alias {
            span = LowerCtx::union_spans(span, self.0.ctx.node_span(alias_node));
        }
        let node = self.0.ctx.alloc_node(
            Node::SelectItem,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, operand);
        if let NodeLink::Node(alias_node) = alias {
            self.0.ctx.attach_child(node, alias_node);
        }
        node
    }
}
