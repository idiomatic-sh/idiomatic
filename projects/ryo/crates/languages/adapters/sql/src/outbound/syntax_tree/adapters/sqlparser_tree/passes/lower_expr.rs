//! SQL expression, function call, CASE, CAST, window, and literal lowering over `sqlparser`.

use super::super::constants::{
    CAST_DOUBLE_COLON, CAST_SAFE, CAST_TRY, DOT_SEP, DOT_STAR_SUFFIX, EMPTY_TEXT, KW_CAST, KW_ELSE,
    KW_OVER, KW_WHEN, LIT_FALSE, LIT_NULL, LIT_TRUE, PRED_IS_NOT_NULL, PRED_IS_NULL, STAR_TEXT,
};
use super::super::schemas;
use super::super::types::{
    DecodedRange, LexemeLookup, ObjectNames, SpanLookup, SqlLabel, SqlNode, SqlSlice, TokenLookback,
};
use super::builder::{LowerCtx, QueryBridge};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, FieldCode, Offset};
use sqlparser::ast::{
    BinaryOperator, CaseWhen, CastKind, DataType, Expr, Function, FunctionArg, FunctionArgExpr,
    FunctionArguments, Ident, InTarget, Spanned as _, UnaryOperator, Value, ValueWithSpan,
    WindowType,
};

/// Closed optional SQL expression reference for `CASE` operand and `ELSE` clauses.
#[derive(Clone, Copy)]
enum OptionalExpr<'a> {
    /// Expression is omitted.
    Absent,
    /// Expression is present.
    Present(&'a Expr),
}

/// Lower any `sqlparser::ast::Expr` into flat `SqlNodeRecord`s.
pub(super) fn lower_expr<Q>(ctx: &mut LowerCtx<'_>, expr: &Expr, role: Role) -> SqlNode
where
    Q: QueryBridge,
{
    if let Expr::Identifier(ident) = expr {
        lower_ident(ctx, ident, role)
    } else if let Expr::CompoundIdentifier(idents) = expr {
        lower_compound_ident(ctx, idents, role)
    } else if let Expr::BinaryOp { left, op, right } = expr {
        lower_binary::<Q>(ctx, left, op, right, role)
    } else if let Expr::UnaryOp { op, expr: inner } = expr {
        lower_unary::<Q>(ctx, *op, inner, role)
    } else if let Expr::IsNull(inner) = expr {
        lower_is_null::<Q>(ctx, expr, inner, role, SqlLabel(PRED_IS_NULL))
    } else if let Expr::IsNotNull(inner) = expr {
        lower_is_null::<Q>(ctx, expr, inner, role, SqlLabel(PRED_IS_NOT_NULL))
    } else if let Expr::Between {
        expr: target,
        low,
        high,
        ..
    } = expr
    {
        lower_between::<Q>(ctx, target, low, high, role)
    } else if let Expr::In {
        expr: target,
        target: in_target,
        ..
    } = expr
    {
        lower_in::<Q>(ctx, expr, target, in_target, role)
    } else {
        lower_expr_extended::<Q>(ctx, expr, role)
    }
}

/// Lower remaining compound, query, call, literal, and wildcard SQL expressions.
fn lower_expr_extended<Q>(ctx: &mut LowerCtx<'_>, expr: &Expr, role: Role) -> SqlNode
where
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
        node
    } else if let Expr::Case {
        case_token,
        end_token,
        operand,
        conditions,
        else_result,
    } = expr
    {
        lower_case::<Q>(
            ctx,
            ctx.raw_span(case_token.0.span),
            ctx.raw_span(end_token.0.span),
            operand
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present),
            conditions,
            else_result
                .as_deref()
                .map_or(OptionalExpr::Absent, OptionalExpr::Present),
            role,
        )
    } else if let Expr::Cast {
        kind,
        expr: inner,
        data_type,
        ..
    } = expr
    {
        lower_cast::<Q>(ctx, expr, kind, inner, data_type, role)
    } else if let Expr::Function(func) = expr {
        lower_function::<Q>(ctx, func, role)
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
        node
    } else if let Expr::Nested(inner) = expr {
        let child = lower_expr::<Q>(ctx, inner, Role::Operand);
        let span = ctx.wrap_parens(ctx.node_span(child));
        let node = ctx.alloc_node(
            Node::NestedExpr,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        ctx.attach_child(node, child);
        node
    } else if let Expr::Value(val) = expr {
        lower_value(ctx, val, role)
    } else if let Expr::Wildcard(tok) = expr {
        let span = ctx.raw_span(tok.0.span);
        let star = ctx.intern_label(SqlLabel(STAR_TEXT));
        ctx.alloc_node(
            Node::Wildcard,
            role,
            span,
            NodeOperator::Absent,
            star,
            DecodedRange::Absent,
        )
    } else if let Expr::QualifiedWildcard(obj, tok) = expr {
        let span = LowerCtx::union_spans(ctx.raw_span(obj.span()), ctx.raw_span(tok.0.span));
        let star = ctx.intern_label(SqlLabel(STAR_TEXT));
        let text = format!("{obj}{DOT_STAR_SUFFIX}");
        let qual = ctx.intern_text(SqlSlice(text.as_str()));
        ctx.alloc_node(Node::Wildcard, role, span, NodeOperator::Absent, star, qual)
    } else {
        let span = ctx.raw_span(expr.span());
        ctx.alloc_node(
            Node::OtherExpr,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        )
    }
}

/// Lower an unqualified `Expr::Identifier`.
fn lower_ident(ctx: &mut LowerCtx<'_>, ident: &Ident, role: Role) -> SqlNode {
    let span = ctx.raw_span(ident.span);
    let name = ctx.intern_text(SqlSlice(ident.value.as_str()));
    ctx.alloc_node(
        Node::ColumnRef,
        role,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    )
}

/// Lower a qualified `Expr::CompoundIdentifier`.
fn lower_compound_ident(ctx: &mut LowerCtx<'_>, idents: &[Ident], role: Role) -> SqlNode {
    let mut span = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let mut parts = Vec::with_capacity(idents.len());
    for ident in idents {
        span = LowerCtx::union_spans(span, ctx.raw_span(ident.span));
        parts.push(ident.value.as_str());
    }
    let tail = parts.last().copied().unwrap_or_default();
    let simple = ctx.intern_text(SqlSlice(tail));
    let qualified = if parts.len() > 1_usize {
        let joined = parts.join(DOT_SEP);
        ctx.intern_text(SqlSlice(joined.as_str()))
    } else {
        DecodedRange::Absent
    };
    ctx.alloc_node(
        Node::ColumnRef,
        role,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    )
}

/// Lower `Expr::BinaryOp`.
fn lower_binary<Q>(
    ctx: &mut LowerCtx<'_>,
    left: &Expr,
    op: &BinaryOperator,
    right: &Expr,
    role: Role,
) -> SqlNode
where
    Q: QueryBridge,
{
    let left_node = lower_expr::<Q>(ctx, left, Role::Left);
    let right_node = lower_expr::<Q>(ctx, right, Role::Right);
    let left_span = ctx.node_span(left_node);
    let right_span = ctx.node_span(right_node);
    let span = LowerCtx::union_spans(left_span, right_span);
    let op_tok = schemas::binary_op_token(op);
    let op_kind = syntax_types::kind_bits(Kind::Token(op_tok));
    let operator = match ctx.find_lexeme_between(left_span.end, right_span.start, op_kind) {
        LexemeLookup::Found(lex) => NodeOperator::Present {
            kind: lex.kind,
            field: FieldCode::NO_FIELD,
            span: lex.span,
        },
        LexemeLookup::Absent => NodeOperator::Absent,
    };
    let node = ctx.alloc_node(
        Node::BinaryExpr,
        role,
        span,
        operator,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, left_node);
    ctx.attach_child(node, right_node);
    node
}

/// Lower `Expr::UnaryOp`.
fn lower_unary<Q>(
    ctx: &mut LowerCtx<'_>,
    op: UnaryOperator,
    inner: &Expr,
    role: Role,
) -> SqlNode
where
    Q: QueryBridge,
{
    let operand = lower_expr::<Q>(ctx, inner, Role::Operand);
    let op_span = ctx.node_span(operand);
    let op_tok = schemas::unary_op_token(op);
    let op_kind = syntax_types::kind_bits(Kind::Token(op_tok));
    let (span, operator) = match ctx.find_prev_token(op_span.start, op_kind) {
        SpanLookup::Found(tok_span) => (
            LowerCtx::union_spans(tok_span, op_span),
            NodeOperator::Present {
                kind: op_kind,
                field: FieldCode::NO_FIELD,
                span: tok_span,
            },
        ),
        SpanLookup::Absent => (op_span, NodeOperator::Absent),
    };
    let node = ctx.alloc_node(
        Node::UnaryExpr,
        role,
        span,
        operator,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, operand);
    node
}

/// Lower `IS NULL` and `IS NOT NULL`.
fn lower_is_null<Q>(
    ctx: &mut LowerCtx<'_>,
    expr: &Expr,
    inner: &Expr,
    role: Role,
    label: SqlLabel,
) -> SqlNode
where
    Q: QueryBridge,
{
    let operand = lower_expr::<Q>(ctx, inner, Role::Operand);
    let span = LowerCtx::union_spans(ctx.raw_span(expr.span()), ctx.node_span(operand));
    let tag_name = ctx.intern_label(label);
    let node = ctx.alloc_node(
        Node::IsNullExpr,
        role,
        span,
        NodeOperator::Absent,
        tag_name,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, operand);
    node
}

/// Lower `BETWEEN low AND high`.
fn lower_between<Q>(
    ctx: &mut LowerCtx<'_>,
    target: &Expr,
    low: &Expr,
    high: &Expr,
    role: Role,
) -> SqlNode
where
    Q: QueryBridge,
{
    let target_node = lower_expr::<Q>(ctx, target, Role::Operand);
    let low_node = lower_expr::<Q>(ctx, low, Role::Left);
    let high_node = lower_expr::<Q>(ctx, high, Role::Right);
    let span = LowerCtx::union_spans(ctx.node_span(target_node), ctx.node_span(high_node));
    let node = ctx.alloc_node(
        Node::BetweenExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, target_node);
    ctx.attach_child(node, low_node);
    ctx.attach_child(node, high_node);
    node
}

/// Lower `Expr::In` across list, subquery, unnest, and table targets.
fn lower_in<Q>(
    ctx: &mut LowerCtx<'_>,
    expr: &Expr,
    target: &Expr,
    in_target: &InTarget,
    role: Role,
) -> SqlNode
where
    Q: QueryBridge,
{
    let target_node = lower_expr::<Q>(ctx, target, Role::Operand);
    match in_target {
        InTarget::List(list) => {
            let mut span =
                LowerCtx::union_spans(ctx.raw_span(expr.span()), ctx.node_span(target_node));
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            for item in list {
                let child = lower_expr::<Q>(ctx, item, Role::None);
                span = LowerCtx::union_spans(span, ctx.node_span(child));
                ctx.attach_child(node, child);
            }
            ctx.set_span(node, span);
            node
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
            node
        }
        InTarget::Unnest(inner) => {
            let unnest_node = lower_expr::<Q>(ctx, inner, Role::None);
            let span =
                LowerCtx::union_spans(ctx.node_span(target_node), ctx.node_span(unnest_node));
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            ctx.attach_child(node, unnest_node);
            node
        }
        InTarget::Table { name, .. } => {
            let span =
                LowerCtx::union_spans(ctx.node_span(target_node), ctx.raw_span(name.span()));
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            node
        }
    }
}

/// Lower `CASE ... WHEN ... THEN ... [ELSE ...] END`.
fn lower_case<Q>(
    ctx: &mut LowerCtx<'_>,
    case_span: ByteSpan,
    end_span: ByteSpan,
    operand: OptionalExpr<'_>,
    conditions: &[CaseWhen],
    else_result: OptionalExpr<'_>,
    role: Role,
) -> SqlNode
where
    Q: QueryBridge,
{
    let mut span = LowerCtx::union_spans(case_span, end_span);
    let node = ctx.alloc_node(
        Node::CaseExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    if let OptionalExpr::Present(op_expr) = operand {
        let op_node = lower_expr::<Q>(ctx, op_expr, Role::Operand);
        span = LowerCtx::union_spans(span, ctx.node_span(op_node));
        ctx.attach_child(node, op_node);
    }
    for branch in conditions {
        let cond_node = lower_expr::<Q>(ctx, &branch.condition, Role::Condition);
        let res_node = lower_expr::<Q>(ctx, &branch.result, Role::Result);
        let mut branch_span =
            LowerCtx::union_spans(ctx.node_span(cond_node), ctx.node_span(res_node));
        if let SpanLookup::Found(when_kw) =
            ctx.find_prev_keyword(branch_span.start, SqlLabel(KW_WHEN))
        {
            branch_span = LowerCtx::union_spans(when_kw, branch_span);
        }
        let when_node = ctx.alloc_node(
            Node::WhenBranch,
            Role::None,
            branch_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        ctx.attach_child(when_node, cond_node);
        ctx.attach_child(when_node, res_node);
        span = LowerCtx::union_spans(span, branch_span);
        ctx.attach_child(node, when_node);
    }
    if let OptionalExpr::Present(else_expr) = else_result {
        let res_node = lower_expr::<Q>(ctx, else_expr, Role::Result);
        let res_span = ctx.node_span(res_node);
        let else_span = match ctx.find_prev_keyword(res_span.start, SqlLabel(KW_ELSE)) {
            SpanLookup::Found(else_kw) => LowerCtx::union_spans(else_kw, res_span),
            SpanLookup::Absent => res_span,
        };
        let else_node = ctx.alloc_node(
            Node::ElseBranch,
            Role::None,
            else_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        ctx.attach_child(else_node, res_node);
        span = LowerCtx::union_spans(span, else_span);
        ctx.attach_child(node, else_node);
    }
    ctx.set_span(node, span);
    node
}

/// Lower `CAST(expr AS type)` and `expr::type`.
fn lower_cast<Q>(
    ctx: &mut LowerCtx<'_>,
    expr: &Expr,
    kind: &CastKind,
    inner: &Expr,
    data_type: &DataType,
    role: Role,
) -> SqlNode
where
    Q: QueryBridge,
{
    let operand = lower_expr::<Q>(ctx, inner, Role::Operand);
    let op_span = ctx.node_span(operand);
    let type_text = data_type.to_string();
    let type_name = ctx.intern_text(SqlSlice(type_text.as_str()));
    let type_span = ByteSpan {
        start: op_span.end,
        end: op_span.end,
    };
    let dt_node = ctx.alloc_node(
        Node::DataType,
        Role::TargetType,
        type_span,
        NodeOperator::Absent,
        type_name,
        DecodedRange::Absent,
    );
    let mut span = LowerCtx::union_spans(ctx.raw_span(expr.span()), op_span);
    let dc_kind = syntax_types::kind_bits(Kind::Token(SqlToken::DoubleColon));
    let operator = if matches!(kind, CastKind::DoubleColon) {
        match ctx.find_next_token(op_span.end, dc_kind) {
            SpanLookup::Found(colon_span) => NodeOperator::Present {
                kind: dc_kind,
                field: FieldCode::NO_FIELD,
                span: colon_span,
            },
            SpanLookup::Absent => NodeOperator::Absent,
        }
    } else {
        if let SpanLookup::Found(cast_kw) =
            ctx.scan_prev_keyword(op_span.start, SqlLabel(KW_CAST), TokenLookback(2_usize))
        {
            span = LowerCtx::union_spans(cast_kw, span);
        }
        NodeOperator::Absent
    };
    let cast_style = match kind {
        CastKind::Cast => ctx.intern_label(SqlLabel(KW_CAST)),
        CastKind::TryCast => ctx.intern_label(SqlLabel(CAST_TRY)),
        CastKind::SafeCast => ctx.intern_label(SqlLabel(CAST_SAFE)),
        CastKind::DoubleColon => ctx.intern_label(SqlLabel(CAST_DOUBLE_COLON)),
    };
    let node = ctx.alloc_node(
        Node::CastExpr,
        role,
        span,
        operator,
        cast_style,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, operand);
    ctx.attach_child(node, dt_node);
    node
}

/// Lower a `Function` call expression (including arguments and optional `OVER` window spec).
fn lower_function<Q>(ctx: &mut LowerCtx<'_>, func: &Function, role: Role) -> SqlNode
where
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
    match &func.args {
        FunctionArguments::None => {}
        FunctionArguments::Subquery(subquery) => {
            let query_node = Q::lower_query(ctx, subquery, Role::Argument);
            span = LowerCtx::union_spans(span, ctx.node_span(query_node));
            ctx.attach_child(node, query_node);
        }
        FunctionArguments::List(list) => {
            let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
            if let SpanLookup::Found(open_paren) = ctx.find_next_token(span.end, lparen) {
                span = LowerCtx::union_spans(span, open_paren);
            }
            for arg in &list.args {
                let child = lower_function_arg::<Q>(ctx, arg, span.end);
                span = LowerCtx::union_spans(span, ctx.node_span(child));
                ctx.attach_child(node, child);
            }
            let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
            if let SpanLookup::Found(close_paren) = ctx.find_next_token(span.end, rparen) {
                span = LowerCtx::union_spans(span, close_paren);
            }
        }
    }
    if let Some(window) = func.over.as_ref() {
        let win_node = lower_window::<Q>(ctx, window, span.end);
        span = LowerCtx::union_spans(span, ctx.node_span(win_node));
        ctx.attach_child(node, win_node);
    }
    ctx.set_span(node, span);
    node
}

/// Lower one `FunctionArg`.
fn lower_function_arg<Q>(ctx: &mut LowerCtx<'_>, arg: &FunctionArg, after: Offset) -> SqlNode
where
    Q: QueryBridge,
{
    let arg_expr = match arg {
        FunctionArg::Named { arg: inner, .. }
        | FunctionArg::ExprNamed { arg: inner, .. }
        | FunctionArg::Unnamed(inner) => inner,
    };
    match arg_expr {
        FunctionArgExpr::Expr(expr) => lower_expr::<Q>(ctx, expr, Role::Argument),
        FunctionArgExpr::Wildcard | FunctionArgExpr::WildcardWithOptions(_) => {
            let raw_arg_span = ctx.raw_span(arg.span());
            let arg_span = if raw_arg_span.end > raw_arg_span.start {
                raw_arg_span
            } else {
                let mul = syntax_types::kind_bits(Kind::Token(SqlToken::Mul));
                match ctx.find_next_token(after, mul) {
                    SpanLookup::Found(star_span) => star_span,
                    SpanLookup::Absent => raw_arg_span,
                }
            };
            let star = ctx.intern_label(SqlLabel(STAR_TEXT));
            ctx.alloc_node(
                Node::Wildcard,
                Role::Argument,
                arg_span,
                NodeOperator::Absent,
                star,
                DecodedRange::Absent,
            )
        }
        FunctionArgExpr::QualifiedWildcard(obj) => {
            let arg_span = ctx.raw_span(obj.span());
            let star = ctx.intern_label(SqlLabel(STAR_TEXT));
            let text = format!("{obj}{DOT_STAR_SUFFIX}");
            let qual = ctx.intern_text(SqlSlice(text.as_str()));
            ctx.alloc_node(
                Node::Wildcard,
                Role::Argument,
                arg_span,
                NodeOperator::Absent,
                star,
                qual,
            )
        }
    }
}

/// Lower an `OVER (...)` window specification.
fn lower_window<Q>(ctx: &mut LowerCtx<'_>, window: &WindowType, after: Offset) -> SqlNode
where
    Q: QueryBridge,
{
    match window {
        WindowType::WindowSpec(spec) => {
            let mut win_span = ByteSpan {
                start: after,
                end: after,
            };
            let mut children = Vec::new();
            for part in &spec.partition_by {
                let part_node = lower_expr::<Q>(ctx, part, Role::None);
                win_span = LowerCtx::union_spans(win_span, ctx.node_span(part_node));
                children.push(part_node);
            }
            if !spec.order_by.is_empty() {
                let order_node = Q::lower_order_by_list(ctx, &spec.order_by);
                win_span = LowerCtx::union_spans(win_span, ctx.node_span(order_node));
                children.push(order_node);
            }
            if let SpanLookup::Found(over_kw) =
                ctx.scan_prev_keyword(win_span.start, SqlLabel(KW_OVER), TokenLookback(4_usize))
            {
                win_span = LowerCtx::union_spans(over_kw, win_span);
            }
            let win_node = ctx.alloc_node(
                Node::WindowSpec,
                Role::Window,
                win_span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            for child in children {
                ctx.attach_child(win_node, child);
            }
            win_node
        }
        WindowType::NamedWindow(ident) => {
            let ident_span = ctx.raw_span(ident.span);
            let win_name = ctx.intern_text(SqlSlice(ident.value.as_str()));
            ctx.alloc_node(
                Node::WindowSpec,
                Role::Window,
                ident_span,
                NodeOperator::Absent,
                win_name,
                DecodedRange::Absent,
            )
        }
    }
}

/// Lower a `ValueWithSpan` literal (`NumberLit`, `StringLit`, `BooleanLit`, `NullLit`).
fn lower_value(ctx: &mut LowerCtx<'_>, val: &ValueWithSpan, role: Role) -> SqlNode {
    let span = ctx.raw_span(val.span);
    let (kind, name) = if let Value::Number(digits, _) = &val.value {
        (Node::NumberLit, ctx.intern_text(SqlSlice(digits.as_str())))
    } else if let Value::Boolean(flag) = &val.value {
        let label = if *flag {
            SqlLabel(LIT_TRUE)
        } else {
            SqlLabel(LIT_FALSE)
        };
        (Node::BooleanLit, ctx.intern_label(label))
    } else if matches!(val.value, Value::Null) {
        (Node::NullLit, ctx.intern_label(SqlLabel(LIT_NULL)))
    } else if let Value::Placeholder(text) = &val.value {
        (Node::OtherExpr, ctx.intern_text(SqlSlice(text.as_str())))
    } else {
        (Node::StringLit, intern_string_value(ctx, &val.value))
    };
    ctx.alloc_node(
        kind,
        role,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    )
}

/// Intern the decoded text of any SQL string literal `Value` variant.
fn intern_string_value(ctx: &mut LowerCtx<'_>, val: &Value) -> DecodedRange {
    let text = match val {
        Value::SingleQuotedString(body)
        | Value::DoubleQuotedString(body)
        | Value::TripleSingleQuotedString(body)
        | Value::TripleDoubleQuotedString(body)
        | Value::EscapedStringLiteral(body)
        | Value::NationalStringLiteral(body)
        | Value::HexStringLiteral(body)
        | Value::SingleQuotedByteStringLiteral(body)
        | Value::DoubleQuotedByteStringLiteral(body)
        | Value::TripleSingleQuotedByteStringLiteral(body)
        | Value::TripleDoubleQuotedByteStringLiteral(body)
        | Value::SingleQuotedRawStringLiteral(body)
        | Value::DoubleQuotedRawStringLiteral(body)
        | Value::TripleSingleQuotedRawStringLiteral(body)
        | Value::TripleDoubleQuotedRawStringLiteral(body)
        | Value::UnicodeStringLiteral(body) => body.as_str(),
        Value::DollarQuotedString(dollar) => dollar.value.as_str(),
        Value::QuoteDelimitedStringLiteral(quoted)
        | Value::NationalQuoteDelimitedStringLiteral(quoted) => quoted.value.as_str(),
        Value::Number(_, _) | Value::Boolean(_) | Value::Null | Value::Placeholder(_) => EMPTY_TEXT,
    };
    ctx.intern_text(SqlSlice(text))
}
