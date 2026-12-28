//! Iterative SQL `WHERE`, `HAVING`, `GROUP BY`, `ORDER BY`, and `LIMIT` / `OFFSET` clause steps.

use super::super::constants::{
    KW_ASC, KW_DESC, KW_FIRST, KW_GROUP, KW_HAVING, KW_LAST, KW_LIMIT, KW_NULLS, KW_OFFSET,
    KW_ORDER, KW_USING, KW_WHERE, SET_EXCEPT, SET_EXCEPT_ALL, SET_EXCEPT_DISTINCT, SET_INTERSECT,
    SET_INTERSECT_ALL, SET_INTERSECT_DISTINCT, SET_UNION, SET_UNION_ALL, SET_UNION_DISTINCT,
};
use super::super::types::{DecodedRange, LowerError, SpanLookup, SqlLabel, SqlNode, TokenLookback};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr::ExprStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use sqlparser::ast::{
    GroupByExpr, Ident, LimitClause, OrderBy, OrderByExpr, OrderByKind, OrderBySort, SetOperator,
    SetQuantifier,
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

/// Keyword spelling variant for a SQL `VALUES` / `VALUE` table constructor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ValueKeywordForm {
    /// Standard plural `VALUES (...)`.
    Values,
    /// MySQL singular `VALUE (...)`.
    Value,
}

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

/// Execute one iterative clause-lowering step on `lo.driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_clause<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    step: ClauseStep<'a>,
) -> Result<(), LowerError> {
    match step {
        ClauseStep::FinishWhere => ClauseLower(lo).finish_where()?,
        ClauseStep::FinishHaving => ClauseLower(lo).finish_having()?,
        ClauseStep::EnterGroupBy(group_by) => ClauseLower(lo).enter_group_by(group_by),
        ClauseStep::FinishGroupBy { count } => ClauseLower(lo).finish_group_by(count)?,
        ClauseStep::EnterOrderBy(order_by) => ClauseLower(lo).enter_order_by(order_by),
        ClauseStep::EnterOrderByList(exprs) => ClauseLower(lo).enter_order_by_list(exprs),
        ClauseStep::FinishOrderByItem(item) => ClauseLower(lo).finish_order_by_item(item)?,
        ClauseStep::FinishOrderByList { count } => ClauseLower(lo).finish_order_by_list(count)?,
        ClauseStep::EnterLimit(clause) => ClauseLower(lo).enter_limit(clause),
        ClauseStep::AttachLimitExpr { parent } => ClauseLower(lo).attach_limit_expr(parent)?,
        ClauseStep::FinishOffsetClause => ClauseLower(lo).finish_offset_clause()?,
        ClauseStep::FinishOffsetCommaLimit { node } => {
            ClauseLower(lo).finish_offset_comma_limit(node)?;
        }
    }
    Ok(())
}

/// Module-local clause lowering cursor wrapping `Lowerer`.
struct ClauseLower<'b, 'a, 'ctx, 'src>(&'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> ClauseLower<'_, 'a, '_, '_> {
    /// Finalize a `WHERE <expr>` clause from its lowered condition on `results`.
    fn finish_where(&mut self) -> Result<(), LowerError> {
        let cond = self.0.driver.pop_node()?;
        let cond_span = self.0.ctx.node_span(cond);
        let where_span = match self
            .0
            .ctx
            .find_prev_keyword(cond_span.start, SqlLabel(KW_WHERE))
        {
            SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, cond_span),
            SpanLookup::Absent => cond_span,
        };
        let node = self.0.ctx.alloc_node(
            Node::WhereClause,
            Role::Where,
            where_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, cond);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Finalize a `HAVING <expr>` clause from its lowered condition on `results`.
    fn finish_having(&mut self) -> Result<(), LowerError> {
        let cond = self.0.driver.pop_node()?;
        let cond_span = self.0.ctx.node_span(cond);
        let having_span = match self
            .0
            .ctx
            .find_prev_keyword(cond_span.start, SqlLabel(KW_HAVING))
        {
            SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, cond_span),
            SpanLookup::Absent => cond_span,
        };
        let node = self.0.ctx.alloc_node(
            Node::HavingClause,
            Role::Having,
            having_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, cond);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Schedule lowering of a `GROUP BY` clause onto `self.0.driver`.
    fn enter_group_by(&mut self, group_by: &'a GroupByExpr) {
        match group_by {
            GroupByExpr::All(_) => {
                let span = ByteSpan {
                    start: self.0.ctx.bom,
                    end: self.0.ctx.bom,
                };
                self.0.driver.push_node(self.0.ctx.alloc_node(
                    Node::GroupByClause,
                    Role::GroupBy,
                    span,
                    NodeOperator::Absent,
                    DecodedRange::Absent,
                    DecodedRange::Absent,
                ));
            }
            GroupByExpr::Expressions(exprs, _) => {
                self.0
                    .driver
                    .push_step(LowerStep::Clause(ClauseStep::FinishGroupBy {
                        count: exprs.len(),
                    }));
                for expr in exprs.iter().rev() {
                    self.0
                        .driver
                        .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
                }
            }
        }
    }

    /// Allocate `Node::GroupByClause` from `count` lowered grouping expressions on `results`.
    fn finish_group_by(&mut self, count: usize) -> Result<(), LowerError> {
        let base = self.0.driver.checked_base(count)?;
        let mut span = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        if let Some(children) = self.0.driver.results.get(base..) {
            for &child in children {
                span = LowerCtx::union_spans(span, self.0.ctx.node_span(child));
            }
        }
        if let SpanLookup::Found(group_kw) =
            self.0
                .ctx
                .scan_prev_keyword(span.start, SqlLabel(KW_GROUP), TokenLookback(3_usize))
        {
            span = LowerCtx::union_spans(group_kw, span);
        }
        let node = self.0.ctx.alloc_node(
            Node::GroupByClause,
            Role::GroupBy,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        if let Some(children) = self.0.driver.results.get(base..) {
            for &child in children {
                self.0.ctx.attach_child(node, child);
            }
        }
        self.0.driver.truncate_results(base);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Schedule lowering of an `ORDER BY` clause onto `self.0.driver`.
    fn enter_order_by(&mut self, order_by: &'a OrderBy) {
        match &order_by.kind {
            OrderByKind::Expressions(exprs) => self.enter_order_by_list(exprs),
            OrderByKind::All(_) => {
                let span = ByteSpan {
                    start: self.0.ctx.bom,
                    end: self.0.ctx.bom,
                };
                self.0.driver.push_node(self.0.ctx.alloc_node(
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

    /// Schedule lowering of an `OrderByExpr` list onto `self.0.driver`.
    fn enter_order_by_list(&mut self, exprs: &'a [OrderByExpr]) {
        self.0
            .driver
            .push_step(LowerStep::Clause(ClauseStep::FinishOrderByList {
                count: exprs.len(),
            }));
        for item in exprs.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::FinishOrderByItem(item)));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &item.expr,
                Role::Operand,
            )));
        }
    }

    /// Finalize a single `OrderByItem` (`expr [ASC|DESC] [NULLS FIRST|LAST]`) from its operand on `results`.
    fn finish_order_by_item(&mut self, item: &OrderByExpr) -> Result<(), LowerError> {
        let expr_node = self.0.driver.pop_node()?;
        let mut span = self.0.ctx.node_span(expr_node);
        let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
        let idx = self
            .0
            .ctx
            .storage
            .lexemes
            .partition_point(|lex| lex.span.start < span.end);
        if let Some(tail) = self.0.ctx.storage.lexemes.get(idx..) {
            for lex in tail {
                if lex.significance == TokenSignificance::Trivia {
                    continue;
                }
                if lex.kind == kw_kind {
                    let text = self.0.ctx.raw_text(lex.span).0;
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
        }
        let dir_name = match &item.options.sort {
            Some(OrderBySort::Asc) => self.0.ctx.intern_label(SqlLabel(KW_ASC)),
            Some(OrderBySort::Desc) => self.0.ctx.intern_label(SqlLabel(KW_DESC)),
            Some(OrderBySort::Using(_)) => self.0.ctx.intern_label(SqlLabel(KW_USING)),
            None => DecodedRange::Absent,
        };
        let node = self.0.ctx.alloc_node(
            Node::OrderByItem,
            Role::None,
            span,
            NodeOperator::Absent,
            dir_name,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, expr_node);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Allocate `Node::OrderByClause` from `count` lowered `OrderByItem` nodes on `results`.
    fn finish_order_by_list(&mut self, count: usize) -> Result<(), LowerError> {
        let base = self.0.driver.checked_base(count)?;
        let mut span = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        if let Some(items) = self.0.driver.results.get(base..) {
            for &item_node in items {
                span = LowerCtx::union_spans(span, self.0.ctx.node_span(item_node));
            }
        }
        if let SpanLookup::Found(order_kw) =
            self.0
                .ctx
                .scan_prev_keyword(span.start, SqlLabel(KW_ORDER), TokenLookback(3_usize))
        {
            span = LowerCtx::union_spans(order_kw, span);
        }
        let node = self.0.ctx.alloc_node(
            Node::OrderByClause,
            Role::OrderBy,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        if let Some(items) = self.0.driver.results.get(base..) {
            for &item_node in items {
                self.0.ctx.attach_child(node, item_node);
            }
        }
        self.0.driver.truncate_results(base);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Allocate `Node::LimitClause` and push its limit/offset expression steps onto `self.0.driver`.
    fn enter_limit(&mut self, clause: &'a LimitClause) {
        let span = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.0.ctx.alloc_node(
            Node::LimitClause,
            Role::Limit,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        match clause {
            LimitClause::LimitOffset { limit, offset, .. } => {
                self.0.driver.push_step(LowerStep::EmitNode(node));
                if let Some(off) = offset.as_ref() {
                    self.0
                        .driver
                        .push_step(LowerStep::AttachAndUnion { parent: node });
                    self.0
                        .driver
                        .push_step(LowerStep::Clause(ClauseStep::FinishOffsetClause));
                    self.0
                        .driver
                        .push_step(LowerStep::Expr(ExprStep::EnterExpr(&off.value, Role::None)));
                }
                if let Some(lim) = limit.as_ref() {
                    self.0
                        .driver
                        .push_step(LowerStep::Clause(ClauseStep::AttachLimitExpr {
                            parent: node,
                        }));
                    self.0
                        .driver
                        .push_step(LowerStep::Expr(ExprStep::EnterExpr(lim, Role::None)));
                }
            }
            LimitClause::OffsetCommaLimit { offset, limit } => {
                self.0
                    .driver
                    .push_step(LowerStep::Clause(ClauseStep::FinishOffsetCommaLimit {
                        node,
                    }));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(limit, Role::None)));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(offset, Role::Offset)));
            }
        }
    }

    /// Attach the lowered `LIMIT` expression onto `parent` and anchor the `LIMIT` keyword span.
    fn attach_limit_expr(&mut self, parent: SqlNode) -> Result<(), LowerError> {
        let lim_node = self.0.driver.pop_node()?;
        let lim_span = self.0.ctx.node_span(lim_node);
        let mut span = self.0.ctx.node_span(parent);
        if let SpanLookup::Found(kw_span) = self
            .0
            .ctx
            .find_prev_keyword(lim_span.start, SqlLabel(KW_LIMIT))
        {
            span = LowerCtx::union_spans(kw_span, span);
        }
        span = LowerCtx::union_spans(span, lim_span);
        self.0.ctx.set_span(parent, span);
        self.0.ctx.attach_child(parent, lim_node);
        Ok(())
    }

    /// Finalize `OFFSET <expr>` from its lowered expression on `results`.
    fn finish_offset_clause(&mut self) -> Result<(), LowerError> {
        let off_expr = self.0.driver.pop_node()?;
        let off_span = self.0.ctx.node_span(off_expr);
        let off_clause_span = match self
            .0
            .ctx
            .find_prev_keyword(off_span.start, SqlLabel(KW_OFFSET))
        {
            SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, off_span),
            SpanLookup::Absent => off_span,
        };
        let off_node = self.0.ctx.alloc_node(
            Node::OffsetClause,
            Role::Offset,
            off_clause_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(off_node, off_expr);
        self.0.driver.push_node(off_node);
        Ok(())
    }

    /// Finalize `LIMIT offset, limit` from the two lowered expressions on `results`.
    fn finish_offset_comma_limit(&mut self, node: SqlNode) -> Result<(), LowerError> {
        let lim_expr = self.0.driver.pop_node()?;
        let off_expr = self.0.driver.pop_node()?;
        let mut span = LowerCtx::union_spans(
            self.0.ctx.node_span(off_expr),
            self.0.ctx.node_span(lim_expr),
        );
        if let SpanLookup::Found(kw_span) =
            self.0.ctx.find_prev_keyword(span.start, SqlLabel(KW_LIMIT))
        {
            span = LowerCtx::union_spans(kw_span, span);
        }
        self.0.ctx.set_span(node, span);
        self.0.ctx.attach_child(node, off_expr);
        self.0.ctx.attach_child(node, lim_expr);
        self.0.driver.push_node(node);
        Ok(())
    }
}
