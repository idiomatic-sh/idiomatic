//! Iterative SQL expression, function call, CASE, CAST, window, and literal lowering over `sqlparser`.

use super::super::constants::{PRED_IS_NOT_NULL, PRED_IS_NULL, STAR_TEXT};
use super::super::types::{DecodedRange, ObjectNames, SpanLookup, SqlLabel, SqlNode};
use super::builder::{LowerCtx, QueryBridge};
use super::lower_expr_nodes;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{
    BinaryOperator, CaseWhen, CastKind, DataType, Expr, Function, FunctionArg, FunctionArgExpr,
    FunctionArguments, InTarget, Spanned as _, UnaryOperator, WindowSpec, WindowType,
};

/// Closed optional SQL expression reference for `CASE` operand and `ELSE` clauses.
#[derive(Clone, Copy)]
enum OptionalExpr<'a> {
    /// Expression is omitted.
    Absent,
    /// Expression is present.
    Present(&'a Expr),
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

/// Pending work item for iterative SQL expression lowering.
enum ExprStep<'a> {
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
    /// Finalize `IN UNNEST(expr)` after its unnest argument has been lowered onto `results`.
    FinishInUnnest {
        /// Already-lowered LHS target operand.
        target_node: SqlNode,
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
    /// Finalize a `WindowSpec` after its `PARTITION BY` expressions have been lowered onto `results`.
    FinishWindowSpec {
        /// Pre-allocated `Node::FunctionCall`.
        func_node: SqlNode,
        /// Source offset immediately after the function call's closing `)`.
        after: Offset,
        /// Borrowed window specification.
        spec: &'a WindowSpec,
    },
    /// Pop a lowered child from `results`, union its span into `parent`, and attach it.
    AttachAndUnion {
        /// Pre-allocated parent node receiving the lowered child.
        parent: SqlNode,
    },
    /// Push a pre-allocated node onto `results` once all its children have been attached.
    EmitNode(SqlNode),
}

/// Lower any `sqlparser::ast::Expr` iteratively into flat `SqlNodeRecord`s.
pub(super) fn lower_expr<Q>(ctx: &mut LowerCtx<'_>, root: &Expr, root_role: Role) -> SqlNode
where
    Q: QueryBridge,
{
    let mut stack = vec![ExprStep::EnterExpr(root, root_role)];
    let mut results: Vec<SqlNode> = Vec::new();
    while let Some(step) = stack.pop() {
        match step {
            ExprStep::EnterExpr(expr, role) => {
                enter_expr::<Q>(ctx, &mut stack, &mut results, expr, role);
            }
            ExprStep::FinishBinary { op, role } => {
                lower_expr_nodes::finish_binary(ctx, &mut results, op, role);
            }
            ExprStep::FinishUnary { op, role } => {
                lower_expr_nodes::finish_unary(ctx, &mut results, op, role);
            }
            ExprStep::FinishIsNull { expr, role, label } => {
                lower_expr_nodes::finish_is_null(ctx, &mut results, expr, role, label);
            }
            ExprStep::FinishBetween { role } => {
                lower_expr_nodes::finish_between(ctx, &mut results, role);
            }
            ExprStep::FinishInTarget {
                expr,
                in_target,
                role,
            } => {
                finish_in_target::<Q>(ctx, &mut stack, &mut results, expr, in_target, role);
            }
            ExprStep::FinishInUnnest { target_node, role } => {
                lower_expr_nodes::finish_in_unnest(ctx, &mut results, target_node, role);
            }
            ExprStep::FinishWhenBranch => {
                lower_expr_nodes::finish_when_branch(ctx, &mut results);
            }
            ExprStep::FinishElseBranch => {
                lower_expr_nodes::finish_else_branch(ctx, &mut results);
            }
            ExprStep::FinishCast {
                expr,
                kind,
                data_type,
                role,
            } => {
                lower_expr_nodes::finish_cast(ctx, &mut results, expr, kind, data_type, role);
            }
            ExprStep::FinishNested { role } => {
                lower_expr_nodes::finish_nested(ctx, &mut results, role);
            }
            ExprStep::EnterFunctionArg { func_node, arg } => {
                enter_function_arg(ctx, &mut stack, func_node, arg);
            }
            ExprStep::FinishFunctionRparen { func_node } => {
                lower_expr_nodes::finish_function_rparen(ctx, func_node);
            }
            ExprStep::EnterWindow { func_node, window } => {
                enter_window(ctx, &mut stack, func_node, window);
            }
            ExprStep::FinishWindowSpec {
                func_node,
                after,
                spec,
            } => {
                lower_expr_nodes::finish_window_spec::<Q>(
                    ctx,
                    &mut results,
                    func_node,
                    after,
                    spec,
                );
            }
            ExprStep::AttachAndUnion { parent } => {
                lower_expr_nodes::attach_and_union(ctx, parent, &mut results);
            }
            ExprStep::EmitNode(node) => results.push(node),
        }
    }
    results.pop().unwrap_or(SqlNode(0_u32))
}

/// Dispatch one `Expr` onto `stack` (for compound nodes) or directly onto `results` (for leaves).
fn enter_expr<'a, Q>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
    results: &mut Vec<SqlNode>,
    expr: &'a Expr,
    role: Role,
) where
    Q: QueryBridge,
{
    if let Expr::Identifier(ident) = expr {
        results.push(lower_expr_nodes::lower_ident(ctx, ident, role));
    } else if let Expr::CompoundIdentifier(idents) = expr {
        results.push(lower_expr_nodes::lower_compound_ident(ctx, idents, role));
    } else if let Expr::BinaryOp { left, op, right } = expr {
        stack.push(ExprStep::FinishBinary { op, role });
        stack.push(ExprStep::EnterExpr(right, Role::Right));
        stack.push(ExprStep::EnterExpr(left, Role::Left));
    } else if let Expr::UnaryOp { op, expr: inner } = expr {
        stack.push(ExprStep::FinishUnary { op: *op, role });
        stack.push(ExprStep::EnterExpr(inner, Role::Operand));
    } else if let Expr::IsNull(inner) = expr {
        stack.push(ExprStep::FinishIsNull {
            expr,
            role,
            label: SqlLabel(PRED_IS_NULL),
        });
        stack.push(ExprStep::EnterExpr(inner, Role::Operand));
    } else if let Expr::IsNotNull(inner) = expr {
        stack.push(ExprStep::FinishIsNull {
            expr,
            role,
            label: SqlLabel(PRED_IS_NOT_NULL),
        });
        stack.push(ExprStep::EnterExpr(inner, Role::Operand));
    } else if let Expr::Between {
        expr: target,
        low,
        high,
        ..
    } = expr
    {
        stack.push(ExprStep::FinishBetween { role });
        stack.push(ExprStep::EnterExpr(high, Role::Right));
        stack.push(ExprStep::EnterExpr(low, Role::Left));
        stack.push(ExprStep::EnterExpr(target, Role::Operand));
    } else if let Expr::In {
        expr: target,
        target: in_target,
        ..
    } = expr
    {
        stack.push(ExprStep::FinishInTarget {
            expr,
            in_target,
            role,
        });
        stack.push(ExprStep::EnterExpr(target, Role::Operand));
    } else {
        enter_expr_extended::<Q>(ctx, stack, results, expr, role);
    }
}

/// Dispatch remaining compound, query, call, literal, and wildcard SQL expressions.
fn enter_expr_extended<'a, Q>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
    results: &mut Vec<SqlNode>,
    expr: &'a Expr,
    role: Role,
) where
    Q: QueryBridge,
{
    if let Expr::Exists { subquery, .. } = expr {
        let query_node = Q::lower_query(ctx, subquery, Role::Body);
        let span = LowerCtx::union_spans(ctx.raw_span(expr.span()), ctx.node_span(query_node));
        let node = ctx.alloc_node(
            Node::ExistsExpr,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        ctx.attach_child(node, query_node);
        results.push(node);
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
            stack,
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
        stack.push(ExprStep::FinishCast {
            expr,
            kind,
            data_type,
            role,
        });
        stack.push(ExprStep::EnterExpr(inner, Role::Operand));
    } else if let Expr::Function(func) = expr {
        enter_function::<Q>(ctx, stack, func, role);
    } else if let Expr::Subquery(subquery) = expr {
        let query_node = Q::lower_query(ctx, subquery, Role::Body);
        let span = ctx.wrap_parens(ctx.node_span(query_node));
        let node = ctx.alloc_node(
            Node::SubqueryExpr,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        ctx.attach_child(node, query_node);
        results.push(node);
    } else if let Expr::Nested(inner) = expr {
        stack.push(ExprStep::FinishNested { role });
        stack.push(ExprStep::EnterExpr(inner, Role::Operand));
    } else if let Expr::Value(val) = expr {
        results.push(lower_expr_nodes::lower_value(ctx, val, role));
    } else if let Expr::Wildcard(tok) = expr {
        let span = ctx.raw_span(tok.0.span);
        let star = ctx.intern_label(SqlLabel(STAR_TEXT));
        results.push(ctx.alloc_node(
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
        results.push(ctx.alloc_node(Node::Wildcard, role, span, NodeOperator::Absent, star, qual));
    } else {
        let span = ctx.raw_span(expr.span());
        results.push(ctx.alloc_node(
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
fn finish_in_target<'a, Q>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
    results: &mut Vec<SqlNode>,
    expr: &'a Expr,
    in_target: &'a InTarget,
    role: Role,
) where
    Q: QueryBridge,
{
    let Some(target_node) = results.pop() else {
        return;
    };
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
            stack.push(ExprStep::EmitNode(node));
            for item in list.iter().rev() {
                stack.push(ExprStep::AttachAndUnion { parent: node });
                stack.push(ExprStep::EnterExpr(item, Role::None));
            }
        }
        InTarget::Subquery(subquery) => {
            let query_node = Q::lower_query(ctx, subquery, Role::Body);
            let span = LowerCtx::union_spans(ctx.node_span(target_node), ctx.node_span(query_node));
            let node = ctx.alloc_node(
                Node::InSubqueryExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            ctx.attach_child(node, query_node);
            results.push(node);
        }
        InTarget::Unnest(inner) => {
            stack.push(ExprStep::FinishInUnnest { target_node, role });
            stack.push(ExprStep::EnterExpr(inner, Role::None));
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
            results.push(node);
        }
    }
}

/// Allocate `Node::CaseExpr` and push its operand, `WHEN` branches, and `ELSE` branch onto `stack`.
fn enter_case<'a>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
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
    stack.push(ExprStep::EmitNode(node));
    if let OptionalExpr::Present(else_expr) = spec.else_result {
        stack.push(ExprStep::AttachAndUnion { parent: node });
        stack.push(ExprStep::FinishElseBranch);
        stack.push(ExprStep::EnterExpr(else_expr, Role::Result));
    }
    for branch in spec.conditions.iter().rev() {
        stack.push(ExprStep::AttachAndUnion { parent: node });
        stack.push(ExprStep::FinishWhenBranch);
        stack.push(ExprStep::EnterExpr(&branch.result, Role::Result));
        stack.push(ExprStep::EnterExpr(&branch.condition, Role::Condition));
    }
    if let OptionalExpr::Present(op_expr) = spec.operand {
        stack.push(ExprStep::AttachAndUnion { parent: node });
        stack.push(ExprStep::EnterExpr(op_expr, Role::Operand));
    }
}

/// Allocate `Node::FunctionCall` and push its arguments, closing paren, and optional window onto `stack`.
fn enter_function<'a, Q>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
    func: &'a Function,
    role: Role,
) where
    Q: QueryBridge,
{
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
    stack.push(ExprStep::EmitNode(node));
    if let Some(window) = func.over.as_ref() {
        stack.push(ExprStep::EnterWindow {
            func_node: node,
            window,
        });
    }
    match &func.args {
        FunctionArguments::None => {}
        FunctionArguments::Subquery(subquery) => {
            let query_node = Q::lower_query(ctx, subquery, Role::Argument);
            span = LowerCtx::union_spans(span, ctx.node_span(query_node));
            ctx.set_span(node, span);
            ctx.attach_child(node, query_node);
        }
        FunctionArguments::List(list) => {
            let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
            if let SpanLookup::Found(open_paren) = ctx.find_next_token(span.end, lparen) {
                span = LowerCtx::union_spans(span, open_paren);
                ctx.set_span(node, span);
            }
            stack.push(ExprStep::FinishFunctionRparen { func_node: node });
            for arg in list.args.iter().rev() {
                stack.push(ExprStep::EnterFunctionArg {
                    func_node: node,
                    arg,
                });
            }
        }
    }
}

/// Push an expression argument onto `stack` or lower a wildcard argument directly onto `func_node`.
fn enter_function_arg<'a>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
    func_node: SqlNode,
    arg: &'a FunctionArg,
) {
    let arg_expr = match arg {
        FunctionArg::Named { arg: inner, .. }
        | FunctionArg::ExprNamed { arg: inner, .. }
        | FunctionArg::Unnamed(inner) => inner,
    };
    if let FunctionArgExpr::Expr(expr) = arg_expr {
        stack.push(ExprStep::AttachAndUnion { parent: func_node });
        stack.push(ExprStep::EnterExpr(expr, Role::Argument));
    } else {
        lower_expr_nodes::lower_wildcard_arg(ctx, func_node, arg, arg_expr);
    }
}

/// Push a `WindowSpec`'s partition expressions onto `stack` or lower a named window directly.
fn enter_window<'a>(
    ctx: &mut LowerCtx<'_>,
    stack: &mut Vec<ExprStep<'a>>,
    func_node: SqlNode,
    window: &'a WindowType,
) {
    match window {
        WindowType::WindowSpec(spec) => {
            let after = ctx.node_span(func_node).end;
            stack.push(ExprStep::FinishWindowSpec {
                func_node,
                after,
                spec,
            });
            for part in spec.partition_by.iter().rev() {
                stack.push(ExprStep::EnterExpr(part, Role::None));
            }
        }
        WindowType::NamedWindow(ident) => {
            lower_expr_nodes::lower_named_window(ctx, func_node, ident);
        }
    }
}
