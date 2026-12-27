//! Non-recursive leaf and post-order node builders for SQL expression lowering.

use super::super::constants::{
    CAST_DOUBLE_COLON, CAST_SAFE, CAST_TRY, DOT_SEP, EMPTY_TEXT, KW_CAST, KW_ELSE, KW_EXISTS,
    KW_NOT, KW_OVER, KW_SAFE_CAST, KW_TRY_CAST, KW_WHEN, LIT_FALSE, LIT_NULL, LIT_TRUE, STAR_TEXT,
};
use super::super::schemas;
use super::super::types::{
    DecodedRange, LexemeLookup, LowerError, NodeLink, SpanLookup, SqlLabel, SqlNode, SqlSlice,
    TextBytePos, TokenLookback,
};
use super::builder::LowerCtx;
use super::lower_driver::LowerDriver;
use super::lower_expr::{Negation, OrderByPresence};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use ryo_language::{ByteSpan, FieldCode, Offset};
use sqlparser::ast::{
    BinaryOperator, CastKind, DataType, FunctionArgExpr, Ident, UnaryOperator, Value, ValueWithSpan,
};

/// Lower an unqualified `Expr::Identifier`.
pub(super) fn lower_ident(ctx: &mut LowerCtx<'_>, ident: &Ident, role: Role) -> SqlNode {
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
pub(super) fn lower_compound_ident(
    ctx: &mut LowerCtx<'_>,
    idents: &[Ident],
    role: Role,
) -> SqlNode {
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

/// Finalize `Expr::BinaryOp` from the two lowered operands on `driver.results`.
pub(super) fn finish_binary(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    op: &BinaryOperator,
    role: Role,
) -> Result<(), LowerError> {
    let right_node = driver.pop_node()?;
    let left_node = driver.pop_node()?;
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
    driver.push_node(node);
    Ok(())
}

/// Finalize `Expr::UnaryOp` from the lowered operand on `driver.results`.
pub(super) fn finish_unary(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    op: UnaryOperator,
    role: Role,
) -> Result<(), LowerError> {
    let operand = driver.pop_node()?;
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
    driver.push_node(node);
    Ok(())
}

/// Finalize `IS NULL` and `IS NOT NULL` from the lowered operand on `driver.results`.
pub(super) fn finish_is_null(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    role: Role,
    label: SqlLabel,
    tail_keywords: &[SqlLabel],
) -> Result<(), LowerError> {
    let operand = driver.pop_node()?;
    let span = ctx.extend_span_keywords(ctx.node_span(operand), tail_keywords);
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
    driver.push_node(node);
    Ok(())
}

/// Finalize `BETWEEN low AND high` from the three lowered operands on `driver.results`.
pub(super) fn finish_between(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    role: Role,
) -> Result<(), LowerError> {
    let high_node = driver.pop_node()?;
    let low_node = driver.pop_node()?;
    let target_node = driver.pop_node()?;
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
    driver.push_node(node);
    Ok(())
}

/// Finalize `IN (SELECT ...)` from `target_node` and its lowered subquery on `driver.results`.
pub(super) fn finish_in_subquery(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    target_node: SqlNode,
    role: Role,
) -> Result<(), LowerError> {
    let query_node = driver.pop_node()?;
    let query_span = ctx.wrap_parens(ctx.node_span(query_node));
    let span = LowerCtx::union_spans(ctx.node_span(target_node), query_span);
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
    driver.push_node(node);
    Ok(())
}

/// Finalize `IN UNNEST(expr)` from `target_node` and the lowered unnest expression on `driver.results`.
pub(super) fn finish_in_unnest(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    target_node: SqlNode,
    role: Role,
) -> Result<(), LowerError> {
    let unnest_node = driver.pop_node()?;
    let span = LowerCtx::union_spans(ctx.node_span(target_node), ctx.node_span(unnest_node));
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
    driver.push_node(node);
    Ok(())
}

/// Finalize `[NOT] EXISTS (SELECT ...)` from its lowered subquery on `driver.results`.
pub(super) fn finish_exists(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    role: Role,
    negation: Negation,
) -> Result<(), LowerError> {
    let query_node = driver.pop_node()?;
    let mut span = ctx.wrap_parens(ctx.node_span(query_node));
    if let SpanLookup::Found(exists_kw) =
        ctx.scan_prev_keyword(span.start, SqlLabel(KW_EXISTS), TokenLookback(2_usize))
    {
        span = LowerCtx::union_spans(exists_kw, span);
        if negation == Negation::Negated
            && let SpanLookup::Found(not_kw) =
                ctx.scan_prev_keyword(span.start, SqlLabel(KW_NOT), TokenLookback(2_usize))
        {
            span = LowerCtx::union_spans(not_kw, span);
        }
    }
    let node = ctx.alloc_node(
        Node::ExistsExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    ctx.attach_child(node, query_node);
    driver.push_node(node);
    Ok(())
}

/// Finalize scalar `(SELECT ...)` subquery from its lowered query on `driver.results`.
pub(super) fn finish_subquery(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    role: Role,
) -> Result<(), LowerError> {
    let query_node = driver.pop_node()?;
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
    driver.push_node(node);
    Ok(())
}

/// Finalize one `WHEN cond THEN result` branch from the two lowered expressions on `driver.results`.
pub(super) fn finish_when_branch(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
) -> Result<(), LowerError> {
    let res_node = driver.pop_node()?;
    let cond_node = driver.pop_node()?;
    let mut branch_span = LowerCtx::union_spans(ctx.node_span(cond_node), ctx.node_span(res_node));
    if let SpanLookup::Found(when_kw) = ctx.find_prev_keyword(branch_span.start, SqlLabel(KW_WHEN))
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
    driver.push_node(when_node);
    Ok(())
}

/// Finalize an `ELSE result` branch from the lowered expression on `driver.results`.
pub(super) fn finish_else_branch(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
) -> Result<(), LowerError> {
    let res_node = driver.pop_node()?;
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
    driver.push_node(else_node);
    Ok(())
}

/// Find the immediately following significant token after `after` (for `expr::type` tail spans).
fn find_next_sig_span(ctx: &LowerCtx<'_>, after: Offset) -> SpanLookup {
    let idx = ctx
        .storage
        .lexemes
        .partition_point(|lex| lex.span.start < after);
    for lex in ctx.storage.lexemes.get(idx..).unwrap_or_default() {
        if lex.significance == TokenSignificance::Trivia {
            continue;
        }
        return SpanLookup::Found(lex.span);
    }
    SpanLookup::Absent
}

/// Finalize `CAST(expr AS type)` and `expr::type` from the lowered operand on `driver.results`.
pub(super) fn finish_cast(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    kind: &CastKind,
    data_type: &DataType,
    role: Role,
) -> Result<(), LowerError> {
    let operand = driver.pop_node()?;
    let op_span = ctx.node_span(operand);
    let type_name = intern_data_type(ctx, data_type);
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
    let mut span = op_span;
    let dc_kind = syntax_types::kind_bits(Kind::Token(SqlToken::DoubleColon));
    let operator = if matches!(kind, CastKind::DoubleColon) {
        match ctx.find_next_token(op_span.end, dc_kind) {
            SpanLookup::Found(colon_span) => {
                span = LowerCtx::union_spans(span, colon_span);
                if let SpanLookup::Found(type_tok) = find_next_sig_span(ctx, colon_span.end) {
                    span = LowerCtx::union_spans(span, type_tok);
                }
                NodeOperator::Present {
                    kind: dc_kind,
                    field: FieldCode::NO_FIELD,
                    span: colon_span,
                }
            }
            SpanLookup::Absent => NodeOperator::Absent,
        }
    } else {
        let cast_kw = match kind {
            CastKind::TryCast => SqlLabel(KW_TRY_CAST),
            CastKind::SafeCast => SqlLabel(KW_SAFE_CAST),
            CastKind::Cast | CastKind::DoubleColon => SqlLabel(KW_CAST),
        };
        if let SpanLookup::Found(kw_span) =
            ctx.scan_prev_keyword(op_span.start, cast_kw, TokenLookback(3_usize))
        {
            span = LowerCtx::union_spans(kw_span, span);
        }
        if let SpanLookup::Found(close_paren) =
            ctx.find_closing_rparen(op_span.end, TokenLookback(16_usize))
        {
            span = LowerCtx::union_spans(span, close_paren);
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
    driver.push_node(node);
    Ok(())
}

/// Format `data_type` directly into `decoded_text` without an intermediate `String` allocation.
fn intern_data_type(ctx: &mut LowerCtx<'_>, data_type: &DataType) -> DecodedRange {
    let start = schemas::checked_u32(ctx.storage.decoded_text.0.len());
    if write!(ctx.storage.decoded_text.0, "{data_type}").is_err() {
        return DecodedRange::Absent;
    }
    let end = schemas::checked_u32(ctx.storage.decoded_text.0.len());
    if start == end {
        DecodedRange::Absent
    } else {
        DecodedRange::Present {
            start: TextBytePos(start),
            end: TextBytePos(end),
        }
    }
}

/// Finalize a parenthesized `Expr::Nested` from its lowered inner operand on `driver.results`.
pub(super) fn finish_nested(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    role: Role,
) -> Result<(), LowerError> {
    let child = driver.pop_node()?;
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
    driver.push_node(node);
    Ok(())
}

/// Expand `node`'s span to include its closing `)` token when present.
pub(super) fn finish_rparen(ctx: &mut LowerCtx<'_>, node: SqlNode) {
    let span = ctx.node_span(node);
    let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
    if let SpanLookup::Found(close_paren) = ctx.find_next_token(span.end, rparen) {
        ctx.set_span(node, LowerCtx::union_spans(span, close_paren));
    }
}

/// Lower a non-expression wildcard `FunctionArg` and attach it directly to `func_node`.
pub(super) fn lower_wildcard_arg(
    ctx: &mut LowerCtx<'_>,
    func_node: SqlNode,
    arg_expr: &FunctionArgExpr,
) {
    let func_span = ctx.node_span(func_node);
    let child = match arg_expr {
        FunctionArgExpr::Wildcard => {
            let mul = syntax_types::kind_bits(Kind::Token(SqlToken::Mul));
            let arg_span = match ctx.find_next_token(func_span.end, mul) {
                SpanLookup::Found(star_span) => star_span,
                SpanLookup::Absent => ByteSpan {
                    start: func_span.end,
                    end: func_span.end,
                },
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
        FunctionArgExpr::WildcardWithOptions(opts) => {
            let arg_span = ctx.raw_span(opts.wildcard_token.0.span);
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
            let arg_span = ctx.object_name_span(obj);
            let star = ctx.intern_label(SqlLabel(STAR_TEXT));
            let qual = ctx.intern_qualified_wildcard(obj);
            ctx.alloc_node(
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
    let updated = LowerCtx::union_spans(func_span, ctx.node_span(child));
    ctx.set_span(func_node, updated);
    ctx.attach_child(func_node, child);
}

/// Finalize an `OVER (PARTITION BY ... ORDER BY ...)` window spec and attach it to `func_node`.
pub(super) fn finish_window_spec(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    func_node: SqlNode,
    after: Offset,
    part_count: usize,
    order_by: OrderByPresence,
) -> Result<(), LowerError> {
    let order_node = match order_by {
        OrderByPresence::Present => NodeLink::Node(driver.pop_node()?),
        OrderByPresence::Absent => NodeLink::None,
    };
    let base = driver.checked_base(part_count)?;
    let mut win_span = ByteSpan {
        start: after,
        end: after,
    };
    for &part_node in driver.results.get(base..).unwrap_or_default() {
        win_span = LowerCtx::union_spans(win_span, ctx.node_span(part_node));
    }
    if let NodeLink::Node(ord) = order_node {
        win_span = LowerCtx::union_spans(win_span, ctx.node_span(ord));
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
    for &part_node in driver.results.get(base..).unwrap_or_default() {
        ctx.attach_child(win_node, part_node);
    }
    driver.results.truncate(base);
    if let NodeLink::Node(ord) = order_node {
        ctx.attach_child(win_node, ord);
    }
    let func_span = LowerCtx::union_spans(ctx.node_span(func_node), ctx.node_span(win_node));
    ctx.set_span(func_node, func_span);
    ctx.attach_child(func_node, win_node);
    Ok(())
}

/// Lower a named `OVER window_name` reference and attach it to `func_node`.
pub(super) fn lower_named_window(ctx: &mut LowerCtx<'_>, func_node: SqlNode, ident: &Ident) {
    let ident_span = ctx.raw_span(ident.span);
    let win_name = ctx.intern_text(SqlSlice(ident.value.as_str()));
    let win_node = ctx.alloc_node(
        Node::WindowSpec,
        Role::Window,
        ident_span,
        NodeOperator::Absent,
        win_name,
        DecodedRange::Absent,
    );
    let func_span = LowerCtx::union_spans(ctx.node_span(func_node), ctx.node_span(win_node));
    ctx.set_span(func_node, func_span);
    ctx.attach_child(func_node, win_node);
}

/// Lower a `ValueWithSpan` literal (`NumberLit`, `StringLit`, `BooleanLit`, `NullLit`).
pub(super) fn lower_value(ctx: &mut LowerCtx<'_>, val: &ValueWithSpan, role: Role) -> SqlNode {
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
