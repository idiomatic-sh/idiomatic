//! Non-recursive leaf and post-order node builders for SQL expression lowering.

use super::super::constants::{
    CAST_DOUBLE_COLON, CAST_SAFE, CAST_TRY, DOT_SEP, EMPTY_TEXT, KW_CAST, KW_ELSE, KW_EXISTS,
    KW_NOT, KW_OVER, KW_SAFE_CAST, KW_TRY_CAST, KW_WHEN, LIT_FALSE, LIT_NULL, LIT_TRUE, STAR_TEXT,
};
use super::super::schemas;
use super::super::types::{
    CastFormatPresence, DecodedRange, LexemeLookup, LowerError, NodeLink, SpanLookup, SqlLabel,
    SqlNode, SqlSlice, StackCount, TokenLookback,
};
use super::builder::SqlLowerCtx;
use super::format_type;
use super::lower_state::{Lowerer, Negation, OrderByPresence, WindowOrigin};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, FieldCode};
use sqlparser::ast::{
    BinaryOperator, CastKind, DataType, FunctionArgExpr, Ident, UnaryOperator, Value, ValueWithSpan,
};

/// Lower an unqualified `Expr::Identifier`.
pub(super) fn lower_ident(lo: &mut Lowerer<'_, '_, '_>, ident: &Ident, role: Role) -> SqlNode {
    let span = lo.ctx.raw_span(ident.span);
    let name = lo.ctx.intern_text(SqlSlice(ident.value.as_str()));
    lo.ctx.alloc_node(
        Node::ColumnRef,
        role,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    )
}

/// Lower a qualified `Expr::CompoundIdentifier`.
pub(super) fn lower_compound_ident(
    lo: &mut Lowerer<'_, '_, '_>,
    idents: &[Ident],
    role: Role,
) -> SqlNode {
    let mut span = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let mut parts = Vec::with_capacity(idents.len());
    for ident in idents {
        span = SqlLowerCtx::union_spans(span, lo.ctx.raw_span(ident.span));
        parts.push(ident.value.as_str());
    }
    let tail = parts.last().copied().unwrap_or_default();
    let simple = lo.ctx.intern_text(SqlSlice(tail));
    let qualified = if parts.len() > 1_usize {
        let joined = parts.join(DOT_SEP);
        lo.ctx.intern_text(SqlSlice(joined.as_str()))
    } else {
        DecodedRange::Absent
    };
    lo.ctx.alloc_node(
        Node::ColumnRef,
        role,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    )
}

/// Finalize `Expr::BinaryOp` from the two lowered operands on `lo.driver.results`.
pub(super) fn finish_binary(
    lo: &mut Lowerer<'_, '_, '_>,
    op: &BinaryOperator,
    role: Role,
) -> Result<(), LowerError> {
    let right_node = lo.driver.pop_node()?;
    let left_node = lo.driver.pop_node()?;
    let left_span = lo.ctx.node_span(left_node);
    let right_span = lo.ctx.node_span(right_node);
    let span = SqlLowerCtx::union_spans(left_span, right_span);
    let op_tok = schemas::binary_op_token(op);
    let op_kind = syntax_types::kind_bits(Kind::Token(op_tok));
    let operator = match lo
        .ctx
        .find_lexeme_between(left_span.end, right_span.start, op_kind)
    {
        LexemeLookup::Found(lex) => NodeOperator::Present {
            kind: lex.kind,
            field: FieldCode::NO_FIELD,
            span: lex.span,
        },
        LexemeLookup::Absent => NodeOperator::Absent,
    };
    let node = lo.ctx.alloc_node(
        Node::BinaryExpr,
        role,
        span,
        operator,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, left_node);
    lo.ctx.attach_child(node, right_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize `Expr::UnaryOp` from the lowered operand on `lo.driver.results`.
pub(super) fn finish_unary(
    lo: &mut Lowerer<'_, '_, '_>,
    op: UnaryOperator,
    role: Role,
) -> Result<(), LowerError> {
    let operand = lo.driver.pop_node()?;
    let op_span = lo.ctx.node_span(operand);
    let op_tok = schemas::unary_op_token(op);
    let op_kind = syntax_types::kind_bits(Kind::Token(op_tok));
    let (span, operator) = match lo.ctx.find_prev_token(op_span.start, op_kind) {
        SpanLookup::Found(tok_span) => (
            SqlLowerCtx::union_spans(tok_span, op_span),
            NodeOperator::Present {
                kind: op_kind,
                field: FieldCode::NO_FIELD,
                span: tok_span,
            },
        ),
        SpanLookup::Absent => (op_span, NodeOperator::Absent),
    };
    let node = lo.ctx.alloc_node(
        Node::UnaryExpr,
        role,
        span,
        operator,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, operand);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize `IS NULL` and `IS NOT NULL` from the lowered operand on `lo.driver.results`.
pub(super) fn finish_is_null(
    lo: &mut Lowerer<'_, '_, '_>,
    role: Role,
    label: SqlLabel,
    tail_keywords: &[SqlLabel],
) -> Result<(), LowerError> {
    let operand = lo.driver.pop_node()?;
    let span = lo
        .ctx
        .extend_span_keywords(lo.ctx.node_span(operand), tail_keywords);
    let tag_name = lo.ctx.intern_label(label);
    let node = lo.ctx.alloc_node(
        Node::IsNullExpr,
        role,
        span,
        NodeOperator::Absent,
        tag_name,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, operand);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize `BETWEEN low AND high` from the three lowered operands on `lo.driver.results`.
pub(super) fn finish_between(lo: &mut Lowerer<'_, '_, '_>, role: Role) -> Result<(), LowerError> {
    let high_node = lo.driver.pop_node()?;
    let low_node = lo.driver.pop_node()?;
    let target_node = lo.driver.pop_node()?;
    let span = SqlLowerCtx::union_spans(lo.ctx.node_span(target_node), lo.ctx.node_span(high_node));
    let node = lo.ctx.alloc_node(
        Node::BetweenExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, target_node);
    lo.ctx.attach_child(node, low_node);
    lo.ctx.attach_child(node, high_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize `IN (SELECT ...)` from `target_node` and its lowered subquery on `lo.driver.results`.
pub(super) fn finish_in_subquery(
    lo: &mut Lowerer<'_, '_, '_>,
    target_node: SqlNode,
    role: Role,
) -> Result<(), LowerError> {
    let query_node = lo.driver.pop_node()?;
    let query_span = lo.ctx.wrap_parens(lo.ctx.node_span(query_node));
    let span = SqlLowerCtx::union_spans(lo.ctx.node_span(target_node), query_span);
    let node = lo.ctx.alloc_node(
        Node::InSubqueryExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, target_node);
    lo.ctx.attach_child(node, query_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize `IN UNNEST(expr)` from `target_node` and the lowered unnest expression on `lo.driver.results`.
pub(super) fn finish_in_unnest(
    lo: &mut Lowerer<'_, '_, '_>,
    target_node: SqlNode,
    role: Role,
) -> Result<(), LowerError> {
    let unnest_node = lo.driver.pop_node()?;
    let span =
        SqlLowerCtx::union_spans(lo.ctx.node_span(target_node), lo.ctx.node_span(unnest_node));
    let node = lo.ctx.alloc_node(
        Node::InListExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, target_node);
    lo.ctx.attach_child(node, unnest_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize `[NOT] EXISTS (SELECT ...)` from its lowered subquery on `lo.driver.results`.
pub(super) fn finish_exists(
    lo: &mut Lowerer<'_, '_, '_>,
    role: Role,
    negation: Negation,
) -> Result<(), LowerError> {
    let query_node = lo.driver.pop_node()?;
    let mut span = lo.ctx.wrap_parens(lo.ctx.node_span(query_node));
    if let SpanLookup::Found(exists_kw) =
        lo.ctx
            .scan_prev_keyword(span.start, SqlLabel(KW_EXISTS), TokenLookback(2_usize))
    {
        span = SqlLowerCtx::union_spans(exists_kw, span);
        if negation == Negation::Negated
            && let SpanLookup::Found(not_kw) =
                lo.ctx
                    .scan_prev_keyword(span.start, SqlLabel(KW_NOT), TokenLookback(2_usize))
        {
            span = SqlLowerCtx::union_spans(not_kw, span);
        }
    }
    let node = lo.ctx.alloc_node(
        Node::ExistsExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, query_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize scalar `(SELECT ...)` subquery from its lowered query on `lo.driver.results`.
pub(super) fn finish_subquery(lo: &mut Lowerer<'_, '_, '_>, role: Role) -> Result<(), LowerError> {
    let query_node = lo.driver.pop_node()?;
    let span = lo.ctx.wrap_parens(lo.ctx.node_span(query_node));
    let node = lo.ctx.alloc_node(
        Node::SubqueryExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, query_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize one `WHEN cond THEN result` branch from the two lowered expressions on `lo.driver.results`.
pub(super) fn finish_when_branch(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    let res_node = lo.driver.pop_node()?;
    let cond_node = lo.driver.pop_node()?;
    let mut branch_span =
        SqlLowerCtx::union_spans(lo.ctx.node_span(cond_node), lo.ctx.node_span(res_node));
    if let SpanLookup::Found(when_kw) = lo
        .ctx
        .find_prev_keyword(branch_span.start, SqlLabel(KW_WHEN))
    {
        branch_span = SqlLowerCtx::union_spans(when_kw, branch_span);
    }
    let when_node = lo.ctx.alloc_node(
        Node::WhenBranch,
        Role::None,
        branch_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(when_node, cond_node);
    lo.ctx.attach_child(when_node, res_node);
    lo.driver.push_node(when_node);
    Ok(())
}

/// Finalize an `ELSE result` branch from the lowered expression on `lo.driver.results`.
pub(super) fn finish_else_branch(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    let res_node = lo.driver.pop_node()?;
    let res_span = lo.ctx.node_span(res_node);
    let else_span = match lo.ctx.find_prev_keyword(res_span.start, SqlLabel(KW_ELSE)) {
        SpanLookup::Found(else_kw) => SqlLowerCtx::union_spans(else_kw, res_span),
        SpanLookup::Absent => res_span,
    };
    let else_node = lo.ctx.alloc_node(
        Node::ElseBranch,
        Role::None,
        else_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(else_node, res_node);
    lo.driver.push_node(else_node);
    Ok(())
}

/// Finalize `CAST(expr AS type)` and `expr::type` from the lowered operand on `lo.driver.results`.
pub(super) fn finish_cast(
    lo: &mut Lowerer<'_, '_, '_>,
    kind: &CastKind,
    data_type: &DataType,
    has_format: CastFormatPresence,
    role: Role,
) -> Result<(), LowerError> {
    let operand = lo.driver.pop_node()?;
    let op_span = lo.ctx.node_span(operand);
    let type_name = format_type::intern_data_type(lo.ctx, data_type);
    let mut span = op_span;
    let dc_kind = syntax_types::kind_bits(Kind::Token(SqlToken::DoubleColon));
    let (type_span, operator) = if matches!(kind, CastKind::DoubleColon) {
        match lo.ctx.find_next_token(op_span.end, dc_kind) {
            SpanLookup::Found(colon_span) => {
                span = SqlLowerCtx::union_spans(span, colon_span);
                let target_span = match lo.ctx.find_double_colon_type_span(colon_span.end) {
                    SpanLookup::Found(ts) => {
                        span = SqlLowerCtx::union_spans(span, ts);
                        ts
                    }
                    SpanLookup::Absent => ByteSpan {
                        start: colon_span.end,
                        end: colon_span.end,
                    },
                };
                (
                    target_span,
                    NodeOperator::Present {
                        kind: dc_kind,
                        field: FieldCode::NO_FIELD,
                        span: colon_span,
                    },
                )
            }
            SpanLookup::Absent => (
                ByteSpan {
                    start: op_span.end,
                    end: op_span.end,
                },
                NodeOperator::Absent,
            ),
        }
    } else {
        let cast_kw = match kind {
            CastKind::TryCast => SqlLabel(KW_TRY_CAST),
            CastKind::SafeCast => SqlLabel(KW_SAFE_CAST),
            CastKind::Cast | CastKind::DoubleColon => SqlLabel(KW_CAST),
        };
        if let SpanLookup::Found(kw_span) =
            lo.ctx
                .scan_prev_keyword(op_span.start, cast_kw, TokenLookback(3_usize))
        {
            span = SqlLowerCtx::union_spans(kw_span, span);
        }
        let tail = lo.ctx.find_cast_type_and_rparen(op_span.end, has_format);
        let target_span = match tail.type_span {
            SpanLookup::Found(ts) => {
                span = SqlLowerCtx::union_spans(span, ts);
                ts
            }
            SpanLookup::Absent => ByteSpan {
                start: op_span.end,
                end: op_span.end,
            },
        };
        if let SpanLookup::Found(close_paren) = tail.close_paren {
            span = SqlLowerCtx::union_spans(span, close_paren);
        }
        (target_span, NodeOperator::Absent)
    };
    let dt_node = lo.ctx.alloc_node(
        Node::DataType,
        Role::TargetType,
        type_span,
        NodeOperator::Absent,
        type_name,
        DecodedRange::Absent,
    );
    let cast_style = match kind {
        CastKind::Cast => lo.ctx.intern_label(SqlLabel(KW_CAST)),
        CastKind::TryCast => lo.ctx.intern_label(SqlLabel(CAST_TRY)),
        CastKind::SafeCast => lo.ctx.intern_label(SqlLabel(CAST_SAFE)),
        CastKind::DoubleColon => lo.ctx.intern_label(SqlLabel(CAST_DOUBLE_COLON)),
    };
    let node = lo.ctx.alloc_node(
        Node::CastExpr,
        role,
        span,
        operator,
        cast_style,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, operand);
    lo.ctx.attach_child(node, dt_node);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize a parenthesized `Expr::Nested` from its lowered inner operand on `lo.driver.results`.
pub(super) fn finish_nested(lo: &mut Lowerer<'_, '_, '_>, role: Role) -> Result<(), LowerError> {
    let child = lo.driver.pop_node()?;
    let span = lo.ctx.wrap_parens(lo.ctx.node_span(child));
    let node = lo.ctx.alloc_node(
        Node::NestedExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, child);
    lo.driver.push_node(node);
    Ok(())
}

/// Expand `node`'s span to include its closing `)` token when present.
pub(super) fn finish_rparen(lo: &mut Lowerer<'_, '_, '_>, node: SqlNode) {
    let span = lo.ctx.node_span(node);
    let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
    if let SpanLookup::Found(close_paren) = lo.ctx.find_next_token(span.end, rparen) {
        lo.ctx
            .set_span(node, SqlLowerCtx::union_spans(span, close_paren));
    }
}

/// Lower a non-expression wildcard `FunctionArg` and attach it directly to `func_node`.
pub(super) fn lower_wildcard_arg(
    lo: &mut Lowerer<'_, '_, '_>,
    func_node: SqlNode,
    arg_expr: &FunctionArgExpr,
) {
    let func_span = lo.ctx.node_span(func_node);
    let child = match arg_expr {
        FunctionArgExpr::Wildcard => {
            let mul = syntax_types::kind_bits(Kind::Token(SqlToken::Mul));
            let arg_span = match lo.ctx.find_next_token(func_span.end, mul) {
                SpanLookup::Found(star_span) => star_span,
                SpanLookup::Absent => ByteSpan {
                    start: func_span.end,
                    end: func_span.end,
                },
            };
            let star = lo.ctx.intern_label(SqlLabel(STAR_TEXT));
            lo.ctx.alloc_node(
                Node::Wildcard,
                Role::Argument,
                arg_span,
                NodeOperator::Absent,
                star,
                DecodedRange::Absent,
            )
        }
        FunctionArgExpr::WildcardWithOptions(opts) => {
            let arg_span = lo.ctx.raw_span(opts.wildcard_token.0.span);
            let star = lo.ctx.intern_label(SqlLabel(STAR_TEXT));
            lo.ctx.alloc_node(
                Node::Wildcard,
                Role::Argument,
                arg_span,
                NodeOperator::Absent,
                star,
                DecodedRange::Absent,
            )
        }
        FunctionArgExpr::QualifiedWildcard(obj) => {
            let arg_span = lo.ctx.object_name_span(obj);
            let star = lo.ctx.intern_label(SqlLabel(STAR_TEXT));
            let qual = lo.ctx.intern_qualified_wildcard(obj);
            lo.ctx.alloc_node(
                Node::Wildcard,
                Role::Argument,
                arg_span,
                NodeOperator::Absent,
                star,
                qual,
            )
        }
        FunctionArgExpr::Expr(_) => return,
    };
    let updated = SqlLowerCtx::union_spans(func_span, lo.ctx.node_span(child));
    lo.ctx.set_span(func_node, updated);
    lo.ctx.attach_child(func_node, child);
}

/// Finalize an `OVER (...)` or `WINDOW w AS (...)` window spec and attach it to `parent_node`.
pub(super) fn finish_window_spec(
    lo: &mut Lowerer<'_, '_, '_>,
    parent_node: SqlNode,
    origin: WindowOrigin,
    part_count: StackCount,
    order_by: OrderByPresence,
    frame_count: StackCount,
) -> Result<(), LowerError> {
    let frame_end = if frame_count.0 >= 2_usize {
        NodeLink::Node(lo.driver.pop_node()?)
    } else {
        NodeLink::None
    };
    let frame_start = if frame_count.0 >= 1_usize {
        NodeLink::Node(lo.driver.pop_node()?)
    } else {
        NodeLink::None
    };
    let frame_nodes = [frame_start, frame_end];
    let order_node = match order_by {
        OrderByPresence::Present => NodeLink::Node(lo.driver.pop_node()?),
        OrderByPresence::Absent => NodeLink::None,
    };
    let base = lo.driver.checked_base(part_count)?;
    let (mut win_span, win_name, paren_search_after) = match origin {
        WindowOrigin::Over { after } => (
            ByteSpan {
                start: after,
                end: after,
            },
            DecodedRange::Absent,
            after,
        ),
        WindowOrigin::Named { name_span, name } => (name_span, name, name_span.end),
    };
    if let Some(parts) = lo.driver.results.get(base.0..) {
        for &part_node in parts {
            win_span = SqlLowerCtx::union_spans(win_span, lo.ctx.node_span(part_node));
        }
    }
    if let NodeLink::Node(ord) = order_node {
        win_span = SqlLowerCtx::union_spans(win_span, lo.ctx.node_span(ord));
    }
    for bound in frame_nodes {
        if let NodeLink::Node(bound_node) = bound {
            win_span = SqlLowerCtx::union_spans(win_span, lo.ctx.node_span(bound_node));
        }
    }
    if matches!(origin, WindowOrigin::Over { .. })
        && let SpanLookup::Found(over_kw) =
            lo.ctx
                .scan_prev_keyword(win_span.start, SqlLabel(KW_OVER), TokenLookback(4_usize))
    {
        win_span = SqlLowerCtx::union_spans(over_kw, win_span);
    }
    if let SpanLookup::Found(close_paren) = lo.ctx.find_matching_rparen_after(paren_search_after) {
        win_span = SqlLowerCtx::union_spans(win_span, close_paren);
    }
    let win_node = lo.ctx.alloc_node(
        Node::WindowSpec,
        Role::Window,
        win_span,
        NodeOperator::Absent,
        win_name,
        DecodedRange::Absent,
    );
    if let Some(parts) = lo.driver.results.get(base.0..) {
        for &part_node in parts {
            lo.ctx.attach_child(win_node, part_node);
        }
    }
    lo.driver.truncate_results(base);
    if let NodeLink::Node(ord) = order_node {
        lo.ctx.attach_child(win_node, ord);
    }
    for bound in frame_nodes {
        if let NodeLink::Node(bound_node) = bound {
            lo.ctx.attach_child(win_node, bound_node);
        }
    }
    let parent_span =
        SqlLowerCtx::union_spans(lo.ctx.node_span(parent_node), lo.ctx.node_span(win_node));
    lo.ctx.set_span(parent_node, parent_span);
    lo.ctx.attach_child(parent_node, win_node);
    Ok(())
}

/// Lower a named `WINDOW w AS base_win` alias definition and attach it to `select_node`.
pub(super) fn lower_named_window_alias(
    lo: &mut Lowerer<'_, '_, '_>,
    select_node: SqlNode,
    name_span: ByteSpan,
    name: DecodedRange,
    ref_ident: &Ident,
) {
    let win_span = SqlLowerCtx::union_spans(name_span, lo.ctx.raw_span(ref_ident.span));
    let win_node = lo.ctx.alloc_node(
        Node::WindowSpec,
        Role::Window,
        win_span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    let select_span =
        SqlLowerCtx::union_spans(lo.ctx.node_span(select_node), lo.ctx.node_span(win_node));
    lo.ctx.set_span(select_node, select_span);
    lo.ctx.attach_child(select_node, win_node);
}

/// Lower a named `OVER window_name` reference and attach it to `func_node`.
pub(super) fn lower_named_window(lo: &mut Lowerer<'_, '_, '_>, func_node: SqlNode, ident: &Ident) {
    let ident_span = lo.ctx.raw_span(ident.span);
    let win_name = lo.ctx.intern_text(SqlSlice(ident.value.as_str()));
    let win_node = lo.ctx.alloc_node(
        Node::WindowSpec,
        Role::Window,
        ident_span,
        NodeOperator::Absent,
        win_name,
        DecodedRange::Absent,
    );
    let func_span =
        SqlLowerCtx::union_spans(lo.ctx.node_span(func_node), lo.ctx.node_span(win_node));
    lo.ctx.set_span(func_node, func_span);
    lo.ctx.attach_child(func_node, win_node);
}

/// Lower a `ValueWithSpan` literal (`NumberLit`, `StringLit`, `BooleanLit`, `NullLit`).
pub(super) fn lower_value(
    lo: &mut Lowerer<'_, '_, '_>,
    val: &ValueWithSpan,
    role: Role,
) -> SqlNode {
    let span = lo.ctx.raw_span(val.span);
    let (kind, name) = if let Value::Number(digits, _) = &val.value {
        (
            Node::NumberLit,
            lo.ctx.intern_text(SqlSlice(digits.as_str())),
        )
    } else if let Value::Boolean(flag) = &val.value {
        let label = if *flag {
            SqlLabel(LIT_TRUE)
        } else {
            SqlLabel(LIT_FALSE)
        };
        (Node::BooleanLit, lo.ctx.intern_label(label))
    } else if matches!(val.value, Value::Null) {
        (Node::NullLit, lo.ctx.intern_label(SqlLabel(LIT_NULL)))
    } else if let Value::Placeholder(text) = &val.value {
        (Node::OtherExpr, lo.ctx.intern_text(SqlSlice(text.as_str())))
    } else {
        (
            Node::StringLit,
            lo.ctx.intern_text(string_value_text(&val.value)),
        )
    };
    lo.ctx.alloc_node(
        kind,
        role,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    )
}

/// Extract the decoded text of any SQL string literal `Value` variant.
fn string_value_text(val: &Value) -> SqlSlice<'_> {
    let raw = match val {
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
    SqlSlice(raw)
}
