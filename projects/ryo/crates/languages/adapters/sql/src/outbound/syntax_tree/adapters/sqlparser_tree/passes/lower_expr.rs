//! Iterative SQL expression, function call, CASE, CAST, window, and literal lowering steps.

use super::super::constants::{
    KW_FALSE, KW_IS, KW_NOT, KW_NULL, KW_TRUE, KW_UNKNOWN, PRED_IS_NOT_NULL, PRED_IS_NULL,
    STAR_TEXT,
};
use super::super::types::{DecodedRange, LowerError, SqlLabel, SqlNode};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr_nodes::ExprNodeLower;
use super::lower_expr_other::{ExprOtherLower, OptionalExprSlice};
use super::lower_query::QueryStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    BinaryOperator, CaseWhen, CastKind, DataType, DictionaryField, Expr as Ex, FunctionArg, Ident,
    InTarget, MapEntry, ObjectName, Query, UnaryOperator, ValueWithSpan, WindowType,
};

/// Closed optional SQL expression reference for `CASE`, `SUBSTRING`, `TRIM`, `LIKE`, and `OVERLAY`.
#[derive(Clone, Copy)]
pub(super) enum OptionalExpr<'a> {
    /// Expression is omitted.
    Absent,
    /// Expression is present.
    Present(&'a Ex),
}

/// Whether a predicate (`IS [NOT] NULL`, `[NOT] EXISTS`) carries a `NOT` modifier.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Negation {
    /// Positive form (`IS NULL`, `EXISTS`).
    Positive,
    /// Negated form (`IS NOT NULL`, `NOT EXISTS`).
    Negated,
}

/// Whether a `WindowSpec` scheduled an `ORDER BY` node onto `driver.results`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OrderByPresence {
    /// Window specification has no `ORDER BY` list.
    Absent,
    /// Window specification pushed one `OrderByClause` atop its partition expressions.
    Present,
}

/// Borrowed components of a SQL `CASE` expression for worklist lowering.
pub(super) struct CaseSpec<'a> {
    /// Span of the leading `CASE` keyword.
    pub(super) case_span: ByteSpan,
    /// Span of the closing `END` keyword.
    pub(super) end_span: ByteSpan,
    /// Optional `CASE <operand>` expression.
    pub(super) operand: OptionalExpr<'a>,
    /// `WHEN ... THEN ...` branches in source order.
    pub(super) conditions: &'a [CaseWhen],
    /// Optional `ELSE <expr>` result.
    pub(super) else_result: OptionalExpr<'a>,
}

/// Trailing keywords for `IS TRUE`.
const TAIL_IS_TRUE: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_TRUE)];
/// Trailing keywords for `IS NOT TRUE`.
const TAIL_IS_NOT_TRUE: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_NOT), SqlLabel(KW_TRUE)];
/// Trailing keywords for `IS FALSE`.
const TAIL_IS_FALSE: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_FALSE)];
/// Trailing keywords for `IS NOT FALSE`.
const TAIL_IS_NOT_FALSE: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_NOT), SqlLabel(KW_FALSE)];
/// Trailing keywords for `IS UNKNOWN`.
const TAIL_IS_UNKNOWN: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_UNKNOWN)];
/// Trailing keywords for `IS NOT UNKNOWN`.
const TAIL_IS_NOT_UNKNOWN: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_NOT), SqlLabel(KW_UNKNOWN)];
/// Trailing keywords for `IS NULL`.
const TAIL_IS_NULL: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_NULL)];
/// Trailing keywords for `IS NOT NULL`.
const TAIL_IS_NOT_NULL: &[SqlLabel] = &[SqlLabel(KW_IS), SqlLabel(KW_NOT), SqlLabel(KW_NULL)];

/// Pending work item for iterative SQL expression lowering on `LowerDriver`.
#[derive(Clone, Copy)]
pub(super) enum ExprStep<'a> {
    /// Lower an `Expr` under `role` and push the resulting `SqlNode` onto `results`.
    EnterExpr(&'a Ex, Role),
    /// Extend `node`'s span across an ordered sequence of immediately following keywords.
    ExtendKeywords {
        /// Pre-allocated node whose children have already unioned their spans.
        node: SqlNode,
        /// Ordered trailing keywords to union into `node`.
        keywords: &'static [SqlLabel],
    },
    /// Finalize `Expr::BinaryOp` from two operands on `results`.
    FinishBinary {
        /// Binary operator from the source AST.
        op: &'a BinaryOperator,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `Expr::UnaryOp` from one operand on `results`.
    FinishUnary {
        /// Unary operator from the source AST.
        op: UnaryOperator,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `IS NULL` / `IS NOT NULL` from one operand on `results`.
    FinishIsNull {
        /// Structural role of the resulting node.
        role: Role,
        /// Canonical `is-null` or `is-not-null` label.
        label: SqlLabel,
        /// Whether `NOT` appears between `IS` and `NULL`.
        negation: Negation,
    },
    /// Finalize `BETWEEN low AND high` from three operands on `results`.
    FinishBetween {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Dispatch `Expr::In` after its target expression has been lowered onto `results`.
    FinishInTarget {
        /// Right-hand `IN` target.
        in_target: &'a InTarget,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `IN (SELECT ...)` after its subquery has been lowered onto `results`.
    FinishInSubquery {
        /// Already-lowered LHS target operand.
        target_node: SqlNode,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `IN UNNEST(expr)` after its unnest argument has been lowered onto `results`.
    FinishInUnnest {
        /// Already-lowered LHS target operand.
        target_node: SqlNode,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize `EXISTS (SELECT ...)` after its subquery has been lowered onto `results`.
    FinishExists {
        /// Structural role of the resulting node.
        role: Role,
        /// Whether `NOT EXISTS` was written.
        negation: Negation,
    },
    /// Finalize scalar `(SELECT ...)` subquery after its query has been lowered onto `results`.
    FinishSubquery {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize one `WHEN cond THEN result` branch from two operands on `results`.
    FinishWhenBranch,
    /// Finalize an `ELSE result` branch from one operand on `results`.
    FinishElseBranch,
    /// Finalize `CAST(expr AS type)` or `expr::type` from one operand on `results`.
    FinishCast {
        /// Cast syntax variant.
        kind: &'a CastKind,
        /// Target SQL data type.
        data_type: &'a DataType,
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Finalize a parenthesized `Expr::Nested` from one operand on `results`.
    FinishNested {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Lower one `FunctionArg` and attach it to `func_node`.
    EnterFunctionArg {
        /// Pre-allocated `Node::FunctionCall` (or parent `TableRef`).
        func_node: SqlNode,
        /// Borrowed function argument AST item.
        arg: &'a FunctionArg,
    },
    /// Expand a node's span to cover an immediately following `)` token when present.
    FinishRparen {
        /// Pre-allocated parent node (`FunctionCall` or `InListExpr`).
        node: SqlNode,
    },
    /// Lower an `OVER (...)` window specification and attach it to `func_node`.
    EnterWindow {
        /// Pre-allocated `Node::FunctionCall`.
        func_node: SqlNode,
        /// Borrowed window specification.
        window: &'a WindowType,
    },
    /// Finalize a `WindowSpec` after its `PARTITION BY` and optional `ORDER BY` lowered onto `results`.
    FinishWindowSpec {
        /// Pre-allocated `Node::FunctionCall`.
        func_node: SqlNode,
        /// Source offset immediately after the function call's closing `)`.
        after: Offset,
        /// Number of lowered `PARTITION BY` expressions on `results`.
        part_count: usize,
        /// Whether an `ORDER BY` clause node sits atop `results`.
        order_by: OrderByPresence,
    },
}

/// Execute one iterative expression-lowering step on `lo.driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_expr<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    step: ExprStep<'a>,
) -> Result<(), LowerError> {
    match step {
        ExprStep::EnterExpr(expr, role) => ExprLower { lowerer: lo, role }.enter(expr)?,
        ExprStep::ExtendKeywords { node, keywords } => {
            let extended = lo
                .ctx
                .extend_span_keywords(lo.ctx.node_span(node), keywords);
            lo.ctx.set_span(node, extended);
        }
        ExprStep::FinishBinary { op, role } => ExprNodeLower(lo).finish_binary(op, role)?,
        ExprStep::FinishUnary { op, role } => ExprNodeLower(lo).finish_unary(op, role)?,
        ExprStep::FinishIsNull {
            role,
            label,
            negation,
        } => {
            let tail = match negation {
                Negation::Positive => TAIL_IS_NULL,
                Negation::Negated => TAIL_IS_NOT_NULL,
            };
            ExprNodeLower(lo).finish_is_null(role, label, tail)?;
        }
        ExprStep::FinishBetween { role } => ExprNodeLower(lo).finish_between(role)?,
        ExprStep::FinishInTarget { in_target, role } => {
            ExprOtherLower(lo).finish_in_target(in_target, role)?;
        }
        ExprStep::FinishInSubquery { target_node, role } => {
            ExprNodeLower(lo).finish_in_subquery(target_node, role)?;
        }
        ExprStep::FinishInUnnest { target_node, role } => {
            ExprNodeLower(lo).finish_in_unnest(target_node, role)?;
        }
        ExprStep::FinishExists { role, negation } => {
            ExprNodeLower(lo).finish_exists(role, negation)?;
        }
        ExprStep::FinishSubquery { role } => ExprNodeLower(lo).finish_subquery(role)?,
        ExprStep::FinishWhenBranch => ExprNodeLower(lo).finish_when_branch()?,
        ExprStep::FinishElseBranch => ExprNodeLower(lo).finish_else_branch()?,
        ExprStep::FinishCast {
            kind,
            data_type,
            role,
        } => ExprNodeLower(lo).finish_cast(kind, data_type, role)?,
        ExprStep::FinishNested { role } => ExprNodeLower(lo).finish_nested(role)?,
        ExprStep::EnterFunctionArg { func_node, arg } => {
            ExprOtherLower(lo).enter_function_arg(func_node, arg);
        }
        ExprStep::FinishRparen { node } => ExprNodeLower(lo).finish_rparen(node),
        ExprStep::EnterWindow { func_node, window } => {
            ExprOtherLower(lo).enter_window(func_node, window);
        }
        ExprStep::FinishWindowSpec {
            func_node,
            after,
            part_count,
            order_by,
        } => ExprNodeLower(lo).finish_window_spec(func_node, after, part_count, order_by)?,
    }
    Ok(())
}

/// Borrowed dispatch cursor keeping exhaustive expression lowering concise and under 100 lines.
struct ExprLower<'b, 'a, 'ctx, 'src> {
    /// Active SQL lowering cursor.
    lowerer: &'b mut Lowerer<'a, 'ctx, 'src>,
    /// Structural role assigned to the lowered expression node.
    role: Role,
}

impl<'a> ExprLower<'_, 'a, '_, '_> {
    /// Exhaustively dispatch every `sqlparser::ast::Expr` variant onto `self.lowerer.driver`.
    pub(super) fn enter(&mut self, expr: &'a Ex) -> Result<(), LowerError> {
        let role = self.role;
        match expr {
            Ex::Identifier(id) => self.ident(id),
            Ex::CompoundIdentifier(ids) => self.compound_ident(ids),
            Ex::Value(val) => self.val(val),
            Ex::TypedString(ts) => self.leaf_other(self.lowerer.ctx.raw_span(ts.value.span)),
            Ex::MatchAgainst {
                columns,
                match_value,
                ..
            } => self.match_against(columns, match_value),
            Ex::Wildcard(tok) => {
                self.wildcard(self.lowerer.ctx.raw_span(tok.0.span), DecodedRange::Absent);
            }
            Ex::QualifiedWildcard(obj, tok) => self.qual_wildcard(obj, tok.0.span),
            Ex::BinaryOp { left, op, right } => self.binary_op(left, op, right),
            Ex::UnaryOp { op, expr } => {
                self.unary_step(ExprStep::FinishUnary { op: *op, role }, expr);
            }
            Ex::IsNull(inner) => self.is_null(inner, Negation::Positive),
            Ex::IsNotNull(inner) => self.is_null(inner, Negation::Negated),
            Ex::Between {
                expr, low, high, ..
            } => self.between(expr, low, high),
            Ex::In { expr, target, .. } => self.in_expr(expr, target),
            Ex::Cast {
                kind,
                expr,
                data_type,
                ..
            } => self.cast_expr(kind, expr, data_type),
            Ex::Nested(inner) => self.unary_step(ExprStep::FinishNested { role }, inner),
            Ex::Exists { .. } => self.enter_exists(expr),
            Ex::Subquery(sq) => self.subq(sq),
            Ex::Function(func) => ExprOtherLower(self.lowerer).enter_function(func, role),
            Ex::IsFalse(_)
            | Ex::IsNotFalse(_)
            | Ex::IsTrue(_)
            | Ex::IsNotTrue(_)
            | Ex::IsUnknown(_)
            | Ex::IsNotUnknown(_) => self.enter_is_bool(expr),
            Ex::Collate { expr, collation } => {
                self.other1_span(self.lowerer.ctx.object_name_span(collation), expr);
            }
            Ex::IsJson { expr, .. }
            | Ex::IsNormalized { expr, .. }
            | Ex::Extract { expr, .. }
            | Ex::Ceil { expr, .. }
            | Ex::Floor { expr, .. }
            | Ex::OuterJoin(expr)
            | Ex::Prior(expr) => self.other1(expr, &[]),
            Ex::Interval(iv) => self.other1(&iv.value, &[]),
            Ex::Prefixed { prefix, value } => {
                self.other1_span(self.lowerer.ctx.raw_span(prefix.span), value);
            }
            Ex::Named { expr, name } => {
                self.other1_span(self.lowerer.ctx.raw_span(name.span), expr);
            }
            Ex::IsDistinctFrom(left, right)
            | Ex::IsNotDistinctFrom(left, right)
            | Ex::AnyOp { left, right, .. }
            | Ex::AllOp { left, right, .. } => self.other2(left, right),
            Ex::RLike { expr, pattern, .. } => self.other2(expr, pattern),
            Ex::AtTimeZone {
                timestamp,
                time_zone,
            } => self.other2(timestamp, time_zone),
            Ex::Position { expr, r#in } => self.other2(expr, r#in),
            Ex::MemberOf(mem) => self.other2(&mem.value, &mem.array),
            Ex::Case { .. }
            | Ex::Like { .. }
            | Ex::ILike { .. }
            | Ex::SimilarTo { .. }
            | Ex::Substring { .. }
            | Ex::Trim { .. }
            | Ex::Overlay { .. } => self.enter_structured(expr)?,
            Ex::Convert { .. } => self.enter_convert(expr),
            Ex::CompoundFieldAccess { root, access_chain } => {
                ExprOtherLower(self.lowerer).enter_compound_field_access(role, root, access_chain);
            }
            Ex::JsonAccess { value, path } => {
                ExprOtherLower(self.lowerer).enter_json_access(role, value, path);
            }
            Ex::GroupingSets(sets) | Ex::Cube(sets) | Ex::Rollup(sets) => {
                ExprOtherLower(self.lowerer).enter_other_nested_slices(role, sets);
            }
            Ex::Tuple(exprs) | Ex::Struct { values: exprs, .. } => {
                ExprOtherLower(self.lowerer).enter_other_slice(role, exprs);
            }
            Ex::Array(arr) => ExprOtherLower(self.lowerer).enter_other_slice(role, &arr.elem),
            Ex::Dictionary(fields) => self.dict(fields),
            Ex::Map(map) => self.map(&map.entries),
            Ex::Lambda(lam) => self.lambda(lam),
        }
        Ok(())
    }

    /// Zero-length span anchored at `bom`.
    const fn empty(&self) -> ByteSpan {
        ByteSpan {
            start: self.lowerer.ctx.bom,
            end: self.lowerer.ctx.bom,
        }
    }

    /// Lower identifier leaf.
    fn ident(&mut self, id: &Ident) {
        let node = ExprNodeLower(self.lowerer).lower_ident(id, self.role);
        self.lowerer.driver.push_node(node);
    }

    /// Lower compound identifier leaf.
    fn compound_ident(&mut self, ids: &[Ident]) {
        let node = ExprNodeLower(self.lowerer).lower_compound_ident(ids, self.role);
        self.lowerer.driver.push_node(node);
    }

    /// Lower literal value leaf.
    fn val(&mut self, val: &ValueWithSpan) {
        let node = ExprNodeLower(self.lowerer).lower_value(val, self.role);
        self.lowerer.driver.push_node(node);
    }

    /// Push a unary finish step and its operand expression onto `driver`.
    fn unary_step(&mut self, finish: ExprStep<'a>, inner: &'a Ex) {
        self.lowerer.driver.push_step(LowerStep::Expr(finish));
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::Operand)));
    }

    /// Push `IS NULL` or `IS NOT NULL` onto `driver`.
    fn is_null(&mut self, inner: &'a Ex, negation: Negation) {
        let label = match negation {
            Negation::Positive => SqlLabel(PRED_IS_NULL),
            Negation::Negated => SqlLabel(PRED_IS_NOT_NULL),
        };
        let finish = ExprStep::FinishIsNull {
            role: self.role,
            label,
            negation,
        };
        self.unary_step(finish, inner);
    }

    /// Push `Expr::BinaryOp` onto `driver`.
    fn binary_op(&mut self, left: &'a Ex, op: &'a BinaryOperator, right: &'a Ex) {
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::FinishBinary {
                op,
                role: self.role,
            }));
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(right, Role::Right)));
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(left, Role::Left)));
    }

    /// Push `Expr::Between` onto `driver`.
    fn between(&mut self, target: &'a Ex, low: &'a Ex, high: &'a Ex) {
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::FinishBetween { role: self.role }));
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(high, Role::Right)));
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(low, Role::Left)));
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(target, Role::Operand)));
    }

    /// Push `EXISTS` onto `driver`.
    fn enter_exists(&mut self, expr: &'a Ex) {
        let Ex::Exists { subquery, negated } = expr else {
            return;
        };
        let negation = if *negated {
            Negation::Negated
        } else {
            Negation::Positive
        };
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::FinishExists {
                role: self.role,
                negation,
            }));
        self.lowerer
            .driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
    }

    /// Push scalar `Subquery` onto `driver`.
    fn subq(&mut self, subquery: &'a Query) {
        self.lowerer
            .driver
            .push_step(LowerStep::Expr(ExprStep::FinishSubquery {
                role: self.role,
            }));
        self.lowerer
            .driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
    }

    /// Schedule `IS [NOT] TRUE/FALSE/UNKNOWN` predicate expressions.
    fn enter_is_bool(&mut self, expr: &'a Ex) {
        let (inner, tail) = if let Ex::IsFalse(inner) = expr {
            (inner, TAIL_IS_FALSE)
        } else if let Ex::IsNotFalse(inner) = expr {
            (inner, TAIL_IS_NOT_FALSE)
        } else if let Ex::IsTrue(inner) = expr {
            (inner, TAIL_IS_TRUE)
        } else if let Ex::IsNotTrue(inner) = expr {
            (inner, TAIL_IS_NOT_TRUE)
        } else if let Ex::IsUnknown(inner) = expr {
            (inner, TAIL_IS_UNKNOWN)
        } else if let Ex::IsNotUnknown(inner) = expr {
            (inner, TAIL_IS_NOT_UNKNOWN)
        } else {
            return;
        };
        let empty = ByteSpan {
            start: self.lowerer.ctx.bom,
            end: self.lowerer.ctx.bom,
        };
        ExprOtherLower(self.lowerer).enter_other_unary(self.role, empty, inner, tail);
    }

    /// Schedule a single-child `OtherExpr` with optional trailing keywords.
    fn other1(&mut self, child: &'a Ex, kw: &'static [SqlLabel]) {
        let empty = self.empty();
        ExprOtherLower(self.lowerer).enter_other_unary(self.role, empty, child, kw);
    }

    /// Schedule a single-child `OtherExpr` anchored with a leaf token span.
    fn other1_span(&mut self, span: ByteSpan, child: &'a Ex) {
        ExprOtherLower(self.lowerer).enter_other_unary(self.role, span, child, &[]);
    }

    /// Schedule a two-child `OtherExpr`.
    fn other2(&mut self, first: &'a Ex, second: &'a Ex) {
        ExprOtherLower(self.lowerer).enter_other_binary(self.role, first, second);
    }

    /// Schedule `Expr::Convert` with optional `charset` anchor span and style expressions.
    fn enter_convert(&mut self, expr: &'a Ex) {
        let Ex::Convert {
            expr: inner,
            charset,
            styles,
            ..
        } = expr
        else {
            return;
        };
        let init_span = charset
            .as_ref()
            .map_or_else(|| self.empty(), |cs| self.lowerer.ctx.object_name_span(cs));
        let node = ExprOtherLower(self.lowerer).alloc_other_container(self.role, init_span);
        for style in styles.iter().rev() {
            ExprOtherLower(self.lowerer).push_other_child(node, style);
        }
        ExprOtherLower(self.lowerer).push_other_child(node, inner);
    }

    /// Schedule `Expr::Dictionary`.
    fn dict(&mut self, fields: &'a [DictionaryField]) {
        let mut span = self.empty();
        for field in fields {
            span = LowerCtx::union_spans(span, self.lowerer.ctx.raw_span(field.key.span));
        }
        let node = ExprOtherLower(self.lowerer).alloc_other_container(self.role, span);
        for field in fields.iter().rev() {
            ExprOtherLower(self.lowerer).push_other_child(node, &field.value);
        }
    }

    /// Schedule `Expr::Map`.
    fn map(&mut self, entries: &'a [MapEntry]) {
        let empty = self.empty();
        let node = ExprOtherLower(self.lowerer).alloc_other_container(self.role, empty);
        for entry in entries.iter().rev() {
            ExprOtherLower(self.lowerer).push_other_child(node, &entry.value);
            ExprOtherLower(self.lowerer).push_other_child(node, &entry.key);
        }
    }

    /// Schedule `Expr::Lambda`.
    fn lambda(&mut self, lambda: &'a sqlparser::ast::LambdaFunction) {
        let mut span = self.empty();
        for param in &lambda.params {
            span = LowerCtx::union_spans(span, self.lowerer.ctx.raw_span(param.name.span));
        }
        self.other1_span(span, &lambda.body);
    }

    /// Lower leaf `OtherExpr` (`TypedString` or `MatchAgainst`).
    fn leaf_other(&mut self, span: ByteSpan) {
        self.lowerer.driver.push_node(self.lowerer.ctx.alloc_node(
            Node::OtherExpr,
            self.role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        ));
    }

    /// Lower `Expr::MatchAgainst` leaf span.
    fn match_against(&mut self, columns: &[ObjectName], match_value: &ValueWithSpan) {
        let mut span = self.lowerer.ctx.raw_span(match_value.span);
        for col in columns {
            span = LowerCtx::union_spans(span, self.lowerer.ctx.object_name_span(col));
        }
        self.leaf_other(span);
    }

    /// Lower a wildcard or qualified wildcard expression.
    fn wildcard(&mut self, span: ByteSpan, qualified: DecodedRange) {
        let star = self.lowerer.ctx.intern_label(SqlLabel(STAR_TEXT));
        self.lowerer.driver.push_node(self.lowerer.ctx.alloc_node(
            Node::Wildcard,
            self.role,
            span,
            NodeOperator::Absent,
            star,
            qualified,
        ));
    }

    /// Lower `Expr::QualifiedWildcard`.
    fn qual_wildcard(&mut self, obj: &ObjectName, tok: sqlparser::tokenizer::Span) {
        let span = LowerCtx::union_spans(
            self.lowerer.ctx.object_name_span(obj),
            self.lowerer.ctx.raw_span(tok),
        );
        let qual = self.lowerer.ctx.intern_qualified_wildcard(obj);
        self.wildcard(span, qual);
    }

    /// Schedule `Expr::In`.
    fn in_expr(&mut self, expr: &'a Ex, in_target: &'a InTarget) {
        let role = self.role;
        self.unary_step(ExprStep::FinishInTarget { in_target, role }, expr);
    }

    /// Schedule `Expr::Cast`.
    fn cast_expr(&mut self, kind: &'a CastKind, expr: &'a Ex, data_type: &'a DataType) {
        let role = self.role;
        self.unary_step(
            ExprStep::FinishCast {
                kind,
                data_type,
                role,
            },
            expr,
        );
    }

    /// Schedule multi-field structured expression variants routed from `enter_expr`.
    fn enter_structured(&mut self, expr: &'a Ex) -> Result<(), LowerError> {
        if let Ex::Case {
            case_token,
            end_token,
            operand,
            conditions,
            else_result,
        } = expr
        {
            let spec = CaseSpec {
                case_span: self.lowerer.ctx.raw_span(case_token.0.span),
                end_span: self.lowerer.ctx.raw_span(end_token.0.span),
                operand: operand
                    .as_deref()
                    .map_or(OptionalExpr::Absent, OptionalExpr::Present),
                conditions,
                else_result: else_result
                    .as_deref()
                    .map_or(OptionalExpr::Absent, OptionalExpr::Present),
            };
            ExprOtherLower(self.lowerer).enter_case(&spec, self.role);
        } else if let Ex::Like {
            expr: target,
            pattern,
            escape_char,
            ..
        }
        | Ex::ILike {
            expr: target,
            pattern,
            escape_char,
            ..
        }
        | Ex::SimilarTo {
            expr: target,
            pattern,
            escape_char,
            ..
        } = expr
        {
            let esc = escape_char
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            ExprOtherLower(self.lowerer).enter_other_ternary_opt(self.role, target, pattern, esc);
        } else if let Ex::Substring {
            expr: inner,
            substring_from,
            substring_for,
            ..
        } = expr
        {
            let from = substring_from
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            let for_len = substring_for
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            ExprOtherLower(self.lowerer)
                .enter_other_one_plus_two_opt(self.role, inner, from, for_len);
        } else if let Ex::Trim {
            trim_what,
            expr: inner,
            trim_characters,
            ..
        } = expr
        {
            let what = trim_what
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            let chars = trim_characters
                .as_deref()
                .map_or(OptionalExprSlice::Absent, OptionalExprSlice::Present);
            ExprOtherLower(self.lowerer).enter_trim(self.role, what, inner, chars);
        } else if let Ex::Overlay {
            expr: target,
            overlay_what,
            overlay_from,
            overlay_for,
        } = expr
        {
            let for_len = overlay_for
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present);
            ExprOtherLower(self.lowerer).enter_overlay(
                self.role,
                target,
                overlay_what,
                overlay_from,
                for_len,
            );
        } else {
            return Err(LowerError::UnexpectedVariant);
        }
        Ok(())
    }
}
