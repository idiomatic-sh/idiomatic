//! Iterative SQL expression, function call, CASE, CAST, window, and literal lowering steps.

use super::super::constants::{
    KW_FALSE, KW_IS, KW_NOT, KW_NULL, KW_TRUE, KW_UNKNOWN, PRED_IS_NOT_NULL, PRED_IS_NULL,
    STAR_TEXT,
};
use super::super::types::{DecodedRange, LowerError, SqlLabel, SqlNode};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr_nodes;
use super::lower_expr_other::{self, OptionalExprSlice};
use super::lower_query::QueryStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    AccessExpr, BinaryOperator, CaseWhen, CastKind, DataType, DictionaryField, Expr as Ex,
    Function, FunctionArg, Ident, InTarget, JsonPath, MapEntry, ObjectName, Query, UnaryOperator,
    ValueWithSpan, WindowType,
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

/// Execute one iterative expression-lowering step on `driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_expr<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    step: ExprStep<'a>,
) -> Result<(), LowerError> {
    match step {
        ExprStep::EnterExpr(expr, role) => enter_expr(ctx, driver, expr, role)?,
        ExprStep::ExtendKeywords { node, keywords } => {
            let extended = ctx.extend_span_keywords(ctx.node_span(node), keywords);
            ctx.set_span(node, extended);
        }
        ExprStep::FinishBinary { op, role } => {
            lower_expr_nodes::finish_binary(ctx, driver, op, role)?;
        }
        ExprStep::FinishUnary { op, role } => {
            lower_expr_nodes::finish_unary(ctx, driver, op, role)?;
        }
        ExprStep::FinishIsNull {
            role,
            label,
            negation,
        } => {
            let tail = match negation {
                Negation::Positive => TAIL_IS_NULL,
                Negation::Negated => TAIL_IS_NOT_NULL,
            };
            lower_expr_nodes::finish_is_null(ctx, driver, role, label, tail)?;
        }
        ExprStep::FinishBetween { role } => {
            lower_expr_nodes::finish_between(ctx, driver, role)?;
        }
        ExprStep::FinishInTarget { in_target, role } => {
            lower_expr_other::finish_in_target(ctx, driver, in_target, role)?;
        }
        ExprStep::FinishInSubquery { target_node, role } => {
            lower_expr_nodes::finish_in_subquery(ctx, driver, target_node, role)?;
        }
        ExprStep::FinishInUnnest { target_node, role } => {
            lower_expr_nodes::finish_in_unnest(ctx, driver, target_node, role)?;
        }
        ExprStep::FinishExists { role, negation } => {
            lower_expr_nodes::finish_exists(ctx, driver, role, negation)?;
        }
        ExprStep::FinishSubquery { role } => {
            lower_expr_nodes::finish_subquery(ctx, driver, role)?;
        }
        ExprStep::FinishWhenBranch => lower_expr_nodes::finish_when_branch(ctx, driver)?,
        ExprStep::FinishElseBranch => lower_expr_nodes::finish_else_branch(ctx, driver)?,
        ExprStep::FinishCast {
            kind,
            data_type,
            role,
        } => lower_expr_nodes::finish_cast(ctx, driver, kind, data_type, role)?,
        ExprStep::FinishNested { role } => lower_expr_nodes::finish_nested(ctx, driver, role)?,
        ExprStep::EnterFunctionArg { func_node, arg } => {
            lower_expr_other::enter_function_arg(ctx, driver, func_node, arg);
        }
        ExprStep::FinishRparen { node } => lower_expr_nodes::finish_rparen(ctx, node),
        ExprStep::EnterWindow { func_node, window } => {
            lower_expr_other::enter_window(ctx, driver, func_node, window);
        }
        ExprStep::FinishWindowSpec {
            func_node,
            after,
            part_count,
            order_by,
        } => lower_expr_nodes::finish_window_spec(
            ctx, driver, func_node, after, part_count, order_by,
        )?,
    }
    Ok(())
}

/// Borrowed dispatch cursor keeping exhaustive `enter_expr` concise and under 100 lines.
struct ExprLower<'a, 'ctx, 'src> {
    /// Mutable lowering cursor.
    ctx: &'ctx mut LowerCtx<'src>,
    /// Shared iterative lowering driver.
    driver: &'ctx mut LowerDriver<'a>,
    /// Structural role assigned to the lowered expression node.
    role: Role,
}

impl<'a> ExprLower<'a, '_, '_> {
    /// Zero-length span anchored at `bom`.
    const fn empty(&self) -> ByteSpan {
        ByteSpan {
            start: self.ctx.bom,
            end: self.ctx.bom,
        }
    }

    /// Lower identifier leaf.
    fn ident(&mut self, id: &Ident) {
        let node = lower_expr_nodes::lower_ident(self.ctx, id, self.role);
        self.driver.push_node(node);
    }

    /// Lower compound identifier leaf.
    fn compound_ident(&mut self, ids: &[Ident]) {
        let node = lower_expr_nodes::lower_compound_ident(self.ctx, ids, self.role);
        self.driver.push_node(node);
    }

    /// Lower literal value leaf.
    fn val(&mut self, val: &ValueWithSpan) {
        let node = lower_expr_nodes::lower_value(self.ctx, val, self.role);
        self.driver.push_node(node);
    }

    /// Push a unary finish step and its operand expression onto `driver`.
    fn unary_step(&mut self, finish: ExprStep<'a>, inner: &'a Ex) {
        self.driver.push_step(LowerStep::Expr(finish));
        self.driver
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
        self.driver
            .push_step(LowerStep::Expr(ExprStep::FinishBinary {
                op,
                role: self.role,
            }));
        self.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(right, Role::Right)));
        self.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(left, Role::Left)));
    }

    /// Push `Expr::Between` onto `driver`.
    fn between(&mut self, target: &'a Ex, low: &'a Ex, high: &'a Ex) {
        self.driver
            .push_step(LowerStep::Expr(ExprStep::FinishBetween { role: self.role }));
        self.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(high, Role::Right)));
        self.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(low, Role::Left)));
        self.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(target, Role::Operand)));
    }

    /// Push `EXISTS` onto `driver`.
    fn exists(&mut self, subquery: &'a Query, negation: Negation) {
        self.driver
            .push_step(LowerStep::Expr(ExprStep::FinishExists {
                role: self.role,
                negation,
            }));
        self.driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
    }

    /// Push scalar `Subquery` onto `driver`.
    fn subq(&mut self, subquery: &'a Query) {
        self.driver
            .push_step(LowerStep::Expr(ExprStep::FinishSubquery {
                role: self.role,
            }));
        self.driver
            .push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
    }

    /// Push `FunctionCall` onto `driver`.
    fn func(&mut self, func: &'a Function) {
        lower_expr_other::enter_function(self.ctx, self.driver, func, self.role);
    }

    /// Schedule a single-child `OtherExpr` with optional trailing keywords.
    fn other1(&mut self, child: &'a Ex, kw: &'static [SqlLabel]) {
        let empty = self.empty();
        lower_expr_other::enter_other_unary(self.ctx, self.driver, self.role, empty, child, kw);
    }

    /// Schedule a single-child `OtherExpr` anchored with a leaf token span.
    fn other1_span(&mut self, span: ByteSpan, child: &'a Ex) {
        lower_expr_other::enter_other_unary(self.ctx, self.driver, self.role, span, child, &[]);
    }

    /// Schedule a two-child `OtherExpr`.
    fn other2(&mut self, first: &'a Ex, second: &'a Ex) {
        lower_expr_other::enter_other_binary(self.ctx, self.driver, self.role, first, second);
    }

    /// Schedule `CompoundFieldAccess`.
    fn field_access(&mut self, root: &'a Ex, chain: &'a [AccessExpr]) {
        lower_expr_other::enter_compound_field_access(
            self.ctx,
            self.driver,
            self.role,
            root,
            chain,
        );
    }

    /// Schedule `JsonAccess`.
    fn json_access(&mut self, value: &'a Ex, path: &'a JsonPath) {
        lower_expr_other::enter_json_access(self.ctx, self.driver, self.role, value, path);
    }

    /// Schedule `GroupingSets` / `Cube` / `Rollup`.
    fn sets(&mut self, sets: &'a [Vec<Ex>]) {
        lower_expr_other::enter_other_nested_slices(self.ctx, self.driver, self.role, sets);
    }

    /// Schedule `Tuple` / `Struct` / `Array`.
    fn slice(&mut self, exprs: &'a [Ex]) {
        lower_expr_other::enter_other_slice(self.ctx, self.driver, self.role, exprs);
    }

    /// Schedule `Expr::Convert` with its operand, optional `charset` anchor span, and styles.
    fn convert(&mut self, inner: &'a Ex, init_span: ByteSpan, styles: &'a [Ex]) {
        let node =
            lower_expr_other::alloc_other_container(self.ctx, self.driver, self.role, init_span);
        for style in styles.iter().rev() {
            lower_expr_other::push_other_child(self.driver, node, style);
        }
        lower_expr_other::push_other_child(self.driver, node, inner);
    }

    /// Schedule `Expr::Dictionary`.
    fn dict(&mut self, fields: &'a [DictionaryField]) {
        let mut span = self.empty();
        for field in fields {
            span = LowerCtx::union_spans(span, self.ctx.raw_span(field.key.span));
        }
        let node = lower_expr_other::alloc_other_container(self.ctx, self.driver, self.role, span);
        for field in fields.iter().rev() {
            lower_expr_other::push_other_child(self.driver, node, &field.value);
        }
    }

    /// Schedule `Expr::Map`.
    fn map(&mut self, entries: &'a [MapEntry]) {
        let empty = self.empty();
        let node = lower_expr_other::alloc_other_container(self.ctx, self.driver, self.role, empty);
        for entry in entries.iter().rev() {
            lower_expr_other::push_other_child(self.driver, node, &entry.value);
            lower_expr_other::push_other_child(self.driver, node, &entry.key);
        }
    }

    /// Schedule `Expr::Lambda`.
    fn lambda(&mut self, lambda: &'a sqlparser::ast::LambdaFunction) {
        let mut span = self.empty();
        for param in &lambda.params {
            span = LowerCtx::union_spans(span, self.ctx.raw_span(param.name.span));
        }
        self.other1_span(span, &lambda.body);
    }

    /// Lower leaf `OtherExpr` (`TypedString` or `MatchAgainst`).
    fn leaf_other(&mut self, span: ByteSpan) {
        self.driver.push_node(self.ctx.alloc_node(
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
        let mut span = self.ctx.raw_span(match_value.span);
        for col in columns {
            span = LowerCtx::union_spans(span, self.ctx.object_name_span(col));
        }
        self.leaf_other(span);
    }

    /// Lower a wildcard or qualified wildcard expression.
    fn wildcard(&mut self, span: ByteSpan, qualified: DecodedRange) {
        let star = self.ctx.intern_label(SqlLabel(STAR_TEXT));
        self.driver.push_node(self.ctx.alloc_node(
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
        let span = LowerCtx::union_spans(self.ctx.object_name_span(obj), self.ctx.raw_span(tok));
        let qual = self.ctx.intern_qualified_wildcard(obj);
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

    /// Schedule `Expr::Like`, `Expr::ILike`, or `Expr::SimilarTo`.
    fn enter_like(&mut self, target: &'a Ex, pattern: &'a Ex, esc: OptionalExpr<'a>) {
        lower_expr_other::enter_other_ternary_opt(
            self.ctx,
            self.driver,
            self.role,
            target,
            pattern,
            esc,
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
                case_span: self.ctx.raw_span(case_token.0.span),
                end_span: self.ctx.raw_span(end_token.0.span),
                operand: operand
                    .as_deref()
                    .map_or(OptionalExpr::Absent, OptionalExpr::Present),
                conditions,
                else_result: else_result
                    .as_deref()
                    .map_or(OptionalExpr::Absent, OptionalExpr::Present),
            };
            lower_expr_other::enter_case(self.ctx, self.driver, &spec, self.role);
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
            self.enter_like(target, pattern, esc);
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
            lower_expr_other::enter_other_one_plus_two_opt(
                self.ctx,
                self.driver,
                self.role,
                inner,
                from,
                for_len,
            );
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
            lower_expr_other::enter_trim(self.ctx, self.driver, self.role, what, inner, chars);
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
            self.enter_overlay_expr(target, overlay_what, overlay_from, for_len);
        } else {
            return Err(LowerError::UnexpectedVariant);
        }
        Ok(())
    }

    /// Schedule `Expr::Overlay` via `lower_expr_other`.
    fn enter_overlay_expr(
        &mut self,
        target: &'a Ex,
        what: &'a Ex,
        from: &'a Ex,
        for_len: OptionalExpr<'a>,
    ) {
        lower_expr_other::enter_overlay(
            self.ctx,
            self.driver,
            self.role,
            target,
            what,
            from,
            for_len,
        );
    }
}

/// Exhaustively dispatch every `sqlparser::ast::Expr` variant onto `driver` with zero wildcards.
fn enter_expr<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    expr: &'a Ex,
    role: Role,
) -> Result<(), LowerError> {
    let mut lo = ExprLower { ctx, driver, role };
    match expr {
        Ex::Identifier(id) => lo.ident(id),
        Ex::CompoundIdentifier(ids) => lo.compound_ident(ids),
        Ex::Value(val) => lo.val(val),
        Ex::TypedString(ts) => lo.leaf_other(lo.ctx.raw_span(ts.value.span)),
        Ex::MatchAgainst {
            columns,
            match_value,
            ..
        } => lo.match_against(columns, match_value),
        Ex::Wildcard(tok) => lo.wildcard(lo.ctx.raw_span(tok.0.span), DecodedRange::Absent),
        Ex::QualifiedWildcard(obj, tok) => lo.qual_wildcard(obj, tok.0.span),
        Ex::BinaryOp { left, op, right } => lo.binary_op(left, op, right),
        Ex::UnaryOp { op, expr } => lo.unary_step(ExprStep::FinishUnary { op: *op, role }, expr),
        Ex::IsNull(inner) => lo.is_null(inner, Negation::Positive),
        Ex::IsNotNull(inner) => lo.is_null(inner, Negation::Negated),
        Ex::Between {
            expr, low, high, ..
        } => lo.between(expr, low, high),
        Ex::In { expr, target, .. } => lo.in_expr(expr, target),
        Ex::Cast {
            kind,
            expr,
            data_type,
            ..
        } => lo.cast_expr(kind, expr, data_type),
        Ex::Nested(inner) => lo.unary_step(ExprStep::FinishNested { role }, inner),
        Ex::Exists { subquery, negated } => {
            let neg = if *negated {
                Negation::Negated
            } else {
                Negation::Positive
            };
            lo.exists(subquery, neg);
        }
        Ex::Subquery(sq) => lo.subq(sq),
        Ex::Function(func) => lo.func(func),
        Ex::IsFalse(inner) => lo.other1(inner, TAIL_IS_FALSE),
        Ex::IsNotFalse(inner) => lo.other1(inner, TAIL_IS_NOT_FALSE),
        Ex::IsTrue(inner) => lo.other1(inner, TAIL_IS_TRUE),
        Ex::IsNotTrue(inner) => lo.other1(inner, TAIL_IS_NOT_TRUE),
        Ex::IsUnknown(inner) => lo.other1(inner, TAIL_IS_UNKNOWN),
        Ex::IsNotUnknown(inner) => lo.other1(inner, TAIL_IS_NOT_UNKNOWN),
        Ex::Collate { expr, collation } => {
            let span = lo.ctx.object_name_span(collation);
            lo.other1_span(span, expr);
        }
        Ex::IsJson { expr, .. }
        | Ex::IsNormalized { expr, .. }
        | Ex::Extract { expr, .. }
        | Ex::Ceil { expr, .. }
        | Ex::Floor { expr, .. } => lo.other1(expr, &[]),
        Ex::OuterJoin(inner) | Ex::Prior(inner) => lo.other1(inner, &[]),
        Ex::Interval(iv) => lo.other1(&iv.value, &[]),
        Ex::Prefixed { prefix, value } => lo.other1_span(lo.ctx.raw_span(prefix.span), value),
        Ex::Named { expr, name } => lo.other1_span(lo.ctx.raw_span(name.span), expr),
        Ex::IsDistinctFrom(left, right)
        | Ex::IsNotDistinctFrom(left, right)
        | Ex::AnyOp { left, right, .. }
        | Ex::AllOp { left, right, .. } => lo.other2(left, right),
        Ex::RLike { expr, pattern, .. } => lo.other2(expr, pattern),
        Ex::AtTimeZone {
            timestamp,
            time_zone,
        } => lo.other2(timestamp, time_zone),
        Ex::Position { expr, r#in } => lo.other2(expr, r#in),
        Ex::MemberOf(mem) => lo.other2(&mem.value, &mem.array),
        Ex::Case { .. }
        | Ex::Like { .. }
        | Ex::ILike { .. }
        | Ex::SimilarTo { .. }
        | Ex::Substring { .. }
        | Ex::Trim { .. }
        | Ex::Overlay { .. } => lo.enter_structured(expr)?,
        Ex::Convert {
            expr,
            charset,
            styles,
            ..
        } => {
            let init_span = charset
                .as_ref()
                .map_or_else(|| lo.empty(), |cs| lo.ctx.object_name_span(cs));
            lo.convert(expr, init_span, styles);
        }
        Ex::CompoundFieldAccess { root, access_chain } => lo.field_access(root, access_chain),
        Ex::JsonAccess { value, path } => lo.json_access(value, path),
        Ex::GroupingSets(sets) | Ex::Cube(sets) | Ex::Rollup(sets) => lo.sets(sets),
        Ex::Tuple(exprs) => lo.slice(exprs),
        Ex::Struct { values, .. } => lo.slice(values),
        Ex::Array(arr) => lo.slice(&arr.elem),
        Ex::Dictionary(fields) => lo.dict(fields),
        Ex::Map(map) => lo.map(&map.entries),
        Ex::Lambda(lam) => lo.lambda(lam),
    }
    Ok(())
}
