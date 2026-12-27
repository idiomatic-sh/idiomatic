//! Iterative SQL expression, function call, CASE, CAST, window, and literal lowering steps.

use super::super::constants::{PRED_IS_NOT_NULL, PRED_IS_NULL, STAR_TEXT};
use super::super::types::{DecodedRange, LowerError, ObjectNames, SpanLookup, SqlLabel, SqlNode};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr_nodes;
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    BinaryOperator, CaseWhen, CastKind, DataType, Expr, Function, FunctionArg, FunctionArgExpr,
    FunctionArguments, InTarget, Spanned as _, UnaryOperator, WindowType,
};

/// Closed optional SQL expression reference for `CASE` operand and `ELSE` clauses.
#[derive(Clone, Copy)]
enum OptionalExpr<'a> {
    /// Expression is omitted.
    Absent,
    /// Expression is present.
    Present(&'a Expr),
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
struct CaseSpec<'a> {
    /// Span of the leading `CASE` keyword.
    case_span: ByteSpan,
    /// Span of the closing `END` keyword.
    end_span: ByteSpan,
    /// Optional `CASE <operand>` expression.
    operand: OptionalExpr<'a>,
    /// `WHEN ... THEN ...` branches in source order.
    conditions: &'a [CaseWhen],
    /// Optional `ELSE <expr>` result.
    else_result: OptionalExpr<'a>,
}

/// Pending work item for iterative SQL expression lowering on `LowerDriver`.
#[derive(Clone, Copy)]
pub(super) enum ExprStep<'a> {
    /// Lower an `Expr` under `role` and push the resulting `SqlNode` onto `results`.
    EnterExpr(&'a Expr, Role),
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
        /// Enclosing expression for span anchoring.
        expr: &'a Expr,
        /// Structural role of the resulting node.
        role: Role,
        /// Canonical `is_null` or `is_not_null` label.
        label: SqlLabel,
    },
    /// Finalize `BETWEEN low AND high` from three operands on `results`.
    FinishBetween {
        /// Structural role of the resulting node.
        role: Role,
    },
    /// Dispatch `Expr::In` after its target expression has been lowered onto `results`.
    FinishInTarget {
        /// Enclosing `IN` expression for span anchoring.
        expr: &'a Expr,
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
        /// Enclosing `EXISTS` expression for span anchoring.
        expr: &'a Expr,
        /// Structural role of the resulting node.
        role: Role,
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
        /// Enclosing `CAST` expression for span anchoring.
        expr: &'a Expr,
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
        /// Pre-allocated `Node::FunctionCall`.
        func_node: SqlNode,
        /// Borrowed function argument AST item.
        arg: &'a FunctionArg,
    },
    /// Expand `func_node`'s span to cover a trailing `)` token when present.
    FinishFunctionRparen {
        /// Pre-allocated `Node::FunctionCall`.
        func_node: SqlNode,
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
        ExprStep::EnterExpr(expr, role) => enter_expr(ctx, driver, expr, role),
        ExprStep::FinishBinary { op, role } => {
            lower_expr_nodes::finish_binary(ctx, driver, op, role)?;
        }
        ExprStep::FinishUnary { op, role } => {
            lower_expr_nodes::finish_unary(ctx, driver, op, role)?;
        }
        ExprStep::FinishIsNull { expr, role, label } => {
            lower_expr_nodes::finish_is_null(ctx, driver, expr, role, label)?;
        }
        ExprStep::FinishBetween { role } => {
            lower_expr_nodes::finish_between(ctx, driver, role)?;
        }
        ExprStep::FinishInTarget {
            expr,
            in_target,
            role,
        } => {
            finish_in_target(ctx, driver, expr, in_target, role)?;
        }
        ExprStep::FinishInSubquery { target_node, role } => {
            lower_expr_nodes::finish_in_subquery(ctx, driver, target_node, role)?;
        }
        ExprStep::FinishInUnnest { target_node, role } => {
            lower_expr_nodes::finish_in_unnest(ctx, driver, target_node, role)?;
        }
        ExprStep::FinishExists { expr, role } => {
            lower_expr_nodes::finish_exists(ctx, driver, expr, role)?;
        }
        ExprStep::FinishSubquery { role } => {
            lower_expr_nodes::finish_subquery(ctx, driver, role)?;
        }
        ExprStep::FinishWhenBranch => {
            lower_expr_nodes::finish_when_branch(ctx, driver)?;
        }
        ExprStep::FinishElseBranch => {
            lower_expr_nodes::finish_else_branch(ctx, driver)?;
        }
        ExprStep::FinishCast {
            expr,
            kind,
            data_type,
            role,
        } => {
            lower_expr_nodes::finish_cast(ctx, driver, expr, kind, data_type, role)?;
        }
        ExprStep::FinishNested { role } => {
            lower_expr_nodes::finish_nested(ctx, driver, role)?;
        }
        ExprStep::EnterFunctionArg { func_node, arg } => {
            enter_function_arg(ctx, driver, func_node, arg);
        }
        ExprStep::FinishFunctionRparen { func_node } => {
            lower_expr_nodes::finish_function_rparen(ctx, func_node);
        }
        ExprStep::EnterWindow { func_node, window } => {
            enter_window(ctx, driver, func_node, window);
        }
        ExprStep::FinishWindowSpec {
            func_node,
            after,
            part_count,
            order_by,
        } => {
            lower_expr_nodes::finish_window_spec(
                ctx, driver, func_node, after, part_count, order_by,
            )?;
        }
    }
    Ok(())
}

/// Dispatch one `Expr` onto `driver.stack` (for compound nodes) or directly onto `driver.results` (for leaves).
fn enter_expr<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    expr: &'a Expr,
    role: Role,
) {
    if let Expr::Identifier(ident) = expr {
        driver.push_node(lower_expr_nodes::lower_ident(ctx, ident, role));
    } else if let Expr::CompoundIdentifier(idents) = expr {
        driver.push_node(lower_expr_nodes::lower_compound_ident(ctx, idents, role));
    } else if let Expr::BinaryOp { left, op, right } = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishBinary { op, role }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(right, Role::Right)));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(left, Role::Left)));
    } else if let Expr::UnaryOp { op, expr: inner } = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishUnary { op: *op, role }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::Operand)));
    } else if let Expr::IsNull(inner) = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishIsNull {
            expr,
            role,
            label: SqlLabel(PRED_IS_NULL),
        }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::Operand)));
    } else if let Expr::IsNotNull(inner) = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishIsNull {
            expr,
            role,
            label: SqlLabel(PRED_IS_NOT_NULL),
        }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::Operand)));
    } else if let Expr::Between {
        expr: target,
        low,
        high,
        ..
    } = expr
    {
        driver.push_step(LowerStep::Expr(ExprStep::FinishBetween { role }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(high, Role::Right)));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(low, Role::Left)));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(target, Role::Operand)));
    } else if let Expr::In {
        expr: target,
        target: in_target,
        ..
    } = expr
    {
        driver.push_step(LowerStep::Expr(ExprStep::FinishInTarget {
            expr,
            in_target,
            role,
        }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(target, Role::Operand)));
    } else {
        enter_expr_extended(ctx, driver, expr, role);
    }
}

/// Dispatch remaining compound, query, call, literal, and wildcard SQL expressions.
fn enter_expr_extended<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    expr: &'a Expr,
    role: Role,
) {
    if let Expr::Exists { subquery, .. } = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishExists { expr, role }));
        driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
            subquery,
            Role::Body,
        )));
    } else if let Expr::Case {
        case_token,
        end_token,
        operand,
        conditions,
        else_result,
    } = expr
    {
        enter_case(
            ctx,
            driver,
            &CaseSpec {
                case_span: ctx.raw_span(case_token.0.span),
                end_span: ctx.raw_span(end_token.0.span),
                operand: operand
                    .as_deref()
                    .map_or(OptionalExpr::Absent, OptionalExpr::Present),
                conditions,
                else_result: else_result
                    .as_deref()
                    .map_or(OptionalExpr::Absent, OptionalExpr::Present),
            },
            role,
        );
    } else if let Expr::Cast {
        kind,
        expr: inner,
        data_type,
        ..
    } = expr
    {
        driver.push_step(LowerStep::Expr(ExprStep::FinishCast {
            expr,
            kind,
            data_type,
            role,
        }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::Operand)));
    } else if let Expr::Function(func) = expr {
        enter_function(ctx, driver, func, role);
    } else if let Expr::Subquery(subquery) = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishSubquery { role }));
        driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
            subquery,
            Role::Body,
        )));
    } else if let Expr::Nested(inner) = expr {
        driver.push_step(LowerStep::Expr(ExprStep::FinishNested { role }));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::Operand)));
    } else if let Expr::Value(val) = expr {
        driver.push_node(lower_expr_nodes::lower_value(ctx, val, role));
    } else if let Expr::Wildcard(tok) = expr {
        let span = ctx.raw_span(tok.0.span);
        let star = ctx.intern_label(SqlLabel(STAR_TEXT));
        driver.push_node(ctx.alloc_node(
            Node::Wildcard,
            role,
            span,
            NodeOperator::Absent,
            star,
            DecodedRange::Absent,
        ));
    } else if let Expr::QualifiedWildcard(obj, tok) = expr {
        let span = LowerCtx::union_spans(ctx.raw_span(obj.span()), ctx.raw_span(tok.0.span));
        let star = ctx.intern_label(SqlLabel(STAR_TEXT));
        let qual = ctx.intern_qualified_wildcard(obj);
        driver.push_node(ctx.alloc_node(
            Node::Wildcard,
            role,
            span,
            NodeOperator::Absent,
            star,
            qual,
        ));
    } else {
        let span = ctx.raw_span(expr.span());
        driver.push_node(ctx.alloc_node(
            Node::OtherExpr,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        ));
    }
}

/// Dispatch the right-hand target of `Expr::In` after its target expression has been lowered.
fn finish_in_target<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    expr: &'a Expr,
    in_target: &'a InTarget,
    role: Role,
) -> Result<(), LowerError> {
    let target_node = driver.pop_node()?;
    match in_target {
        InTarget::List(list) => {
            let span = LowerCtx::union_spans(ctx.raw_span(expr.span()), ctx.node_span(target_node));
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            driver.push_step(LowerStep::EmitNode(node));
            for item in list.iter().rev() {
                driver.push_step(LowerStep::AttachAndUnion { parent: node });
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
            }
        }
        InTarget::Subquery(subquery) => {
            driver.push_step(LowerStep::Expr(ExprStep::FinishInSubquery {
                target_node,
                role,
            }));
            driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
        }
        InTarget::Unnest(inner) => {
            driver.push_step(LowerStep::Expr(ExprStep::FinishInUnnest {
                target_node,
                role,
            }));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::None)));
        }
        InTarget::Table { name, .. } => {
            let span = LowerCtx::union_spans(ctx.node_span(target_node), ctx.raw_span(name.span()));
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            driver.push_node(node);
        }
    }
    Ok(())
}

/// Allocate `Node::CaseExpr` and push its operand, `WHEN` branches, and `ELSE` branch onto `driver`.
fn enter_case<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    spec: &CaseSpec<'a>,
    role: Role,
) {
    let span = LowerCtx::union_spans(spec.case_span, spec.end_span);
    let node = ctx.alloc_node(
        Node::CaseExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let OptionalExpr::Present(else_expr) = spec.else_result {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::FinishElseBranch));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            else_expr,
            Role::Result,
        )));
    }
    for branch in spec.conditions.iter().rev() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::FinishWhenBranch));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &branch.result,
            Role::Result,
        )));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &branch.condition,
            Role::Condition,
        )));
    }
    if let OptionalExpr::Present(op_expr) = spec.operand {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(op_expr, Role::Operand)));
    }
}

/// Allocate `Node::FunctionCall` and push its arguments, closing paren, and optional window onto `driver`.
fn enter_function<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    func: &'a Function,
    role: Role,
) {
    let mut span = ctx.raw_span(func.span());
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&func.name);
    let node = ctx.alloc_node(
        Node::FunctionCall,
        role,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(window) = func.over.as_ref() {
        driver.push_step(LowerStep::Expr(ExprStep::EnterWindow {
            func_node: node,
            window,
        }));
    }
    match &func.args {
        FunctionArguments::None => {}
        FunctionArguments::Subquery(subquery) => {
            driver.push_step(LowerStep::AttachAndUnion { parent: node });
            driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Argument,
            )));
        }
        FunctionArguments::List(list) => {
            let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
            if let SpanLookup::Found(open_paren) = ctx.find_next_token(span.end, lparen) {
                span = LowerCtx::union_spans(span, open_paren);
                ctx.set_span(node, span);
            }
            driver.push_step(LowerStep::Expr(ExprStep::FinishFunctionRparen {
                func_node: node,
            }));
            for arg in list.args.iter().rev() {
                driver.push_step(LowerStep::Expr(ExprStep::EnterFunctionArg {
                    func_node: node,
                    arg,
                }));
            }
        }
    }
}

/// Push an expression argument onto `driver` or lower a wildcard argument directly onto `func_node`.
fn enter_function_arg<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    func_node: SqlNode,
    arg: &'a FunctionArg,
) {
    let arg_expr = match arg {
        FunctionArg::Named { arg: inner, .. }
        | FunctionArg::ExprNamed { arg: inner, .. }
        | FunctionArg::Unnamed(inner) => inner,
    };
    if let FunctionArgExpr::Expr(expr) = arg_expr {
        driver.push_step(LowerStep::AttachAndUnion { parent: func_node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Argument)));
    } else {
        lower_expr_nodes::lower_wildcard_arg(ctx, func_node, arg, arg_expr);
    }
}

/// Push a `WindowSpec`'s partition/order expressions onto `driver` or lower a named window directly.
fn enter_window<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    func_node: SqlNode,
    window: &'a WindowType,
) {
    match window {
        WindowType::WindowSpec(spec) => {
            let after = ctx.node_span(func_node).end;
            let order_by = if spec.order_by.is_empty() {
                OrderByPresence::Absent
            } else {
                OrderByPresence::Present
            };
            driver.push_step(LowerStep::Expr(ExprStep::FinishWindowSpec {
                func_node,
                after,
                part_count: spec.partition_by.len(),
                order_by,
            }));
            if !spec.order_by.is_empty() {
                driver.push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                    &spec.order_by,
                )));
            }
            for part in spec.partition_by.iter().rev() {
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(part, Role::None)));
            }
        }
        WindowType::NamedWindow(ident) => {
            lower_expr_nodes::lower_named_window(ctx, func_node, ident);
        }
    }
}
