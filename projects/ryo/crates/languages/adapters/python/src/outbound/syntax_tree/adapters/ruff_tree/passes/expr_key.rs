//! Canonical structural expression key (`SyntaxProperty::ExpressionKey`) for `ruff_tree`.

use super::super::constants::{
    KEY_ATTR_OPEN, KEY_AWAIT_OPEN, KEY_BOOL_FALSE, KEY_BOOL_TRUE, KEY_BYTES_OPEN, KEY_CALL_OPEN,
    KEY_CMP_OPEN, KEY_DICT_OPEN, KEY_DOUBLE_STAR, KEY_ELLIPSIS, KEY_IF_OPEN, KEY_LIST_OPEN,
    KEY_NAME_OPEN, KEY_NAMED_OPEN, KEY_NONE, KEY_RAW_OPEN, KEY_SET_OPEN, KEY_SLICE_OPEN,
    KEY_STAR_OPEN, KEY_SUB_CLOSE, KEY_SUB_OPEN, KEY_TUPLE_OPEN, KEY_WALRUS, KEY_YIELD_FROM_OPEN,
    KEY_YIELD_OPEN,
};
use super::super::schemas;
use super::super::types::{FactMiss, KeyBuffer, SourceText};
use core::fmt::{Arguments, Write as _};
use ruff_python_ast::{AnyNodeRef, CmpOp, DictItem, Expr, ExprRef, Keyword, Number};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Deferred token or sub-expression queued onto the iterative key-serialization worklist.
enum KeyWork<'a> {
    /// Serialize this Python expression node preserving distinct numeric/boolean types.
    Expr(ExprRef<'a>),
    /// Serialize a Python tuple element, canonicalizing numeric/boolean/unary-numeric literals via `NumericOrder`.
    TupleElt(ExprRef<'a>),
    /// Emit a static delimiter string.
    Str(&'static str),
    /// Emit a single static ASCII delimiter character.
    Char(char),
    /// Emit an NFKC-normalized identifier text.
    Ident(&'a str),
    /// Emit a formatted comparison operator separator `,Op,`.
    CmpOp(CmpOp),
}

/// Append formatted text into `out` (infallible on `String`).
fn append_fmt(out: &mut KeyBuffer, args: Arguments<'_>) {
    if let Err(err) = out.0.write_fmt(args) {
        debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
    }
}

/// Append hex-encoded bytes for one `BytesLiteral` part into `out`.
fn write_bytes_part(part: &[u8], out: &mut KeyBuffer) {
    for byte in part {
        append_fmt(out, format_args!("{byte:02x}"));
    }
}

/// Queue a comma-separated sequence of typed expressions onto `stack` in reverse source order.
fn push_expr_list<'a>(exprs: &'a [Expr], stack: &mut Vec<KeyWork<'a>>) {
    for (idx, item) in exprs.iter().enumerate().rev() {
        stack.push(KeyWork::Expr(ExprRef::from(item)));
        if idx > 0 {
            stack.push(KeyWork::Char(','));
        }
    }
}

/// Queue a comma-separated sequence of tuple elements onto `stack` in reverse source order.
fn push_tuple_elts<'a>(exprs: &'a [Expr], stack: &mut Vec<KeyWork<'a>>) {
    for (idx, item) in exprs.iter().enumerate().rev() {
        stack.push(KeyWork::TupleElt(ExprRef::from(item)));
        if idx > 0 {
            stack.push(KeyWork::Char(','));
        }
    }
}

/// Push one expression onto `stack` preserving distinct numeric/boolean types.
#[inline]
fn push_typed<'a>(expr: &'a Expr, stack: &mut Vec<KeyWork<'a>>) {
    stack.push(KeyWork::Expr(ExprRef::from(expr)));
}

/// Queue comma-separated keyword arguments onto `stack` in reverse source order.
fn push_keywords<'a>(keywords: &'a [Keyword], stack: &mut Vec<KeyWork<'a>>) {
    for (idx, kw) in keywords.iter().enumerate().rev() {
        push_typed(&kw.value, stack);
        if let Some(arg) = &kw.arg {
            stack.push(KeyWork::Char('='));
            stack.push(KeyWork::Ident(arg.as_str()));
        } else {
            stack.push(KeyWork::Str(KEY_DOUBLE_STAR));
        }
        if idx > 0 {
            stack.push(KeyWork::Char(','));
        }
    }
}

/// Queue comma-separated dict key/value entries onto `stack` in reverse source order.
fn push_dict_items<'a>(items: &'a [DictItem], stack: &mut Vec<KeyWork<'a>>) {
    for (idx, item) in items.iter().enumerate().rev() {
        push_typed(&item.value, stack);
        stack.push(KeyWork::Char(':'));
        if let Some(key) = &item.key {
            push_typed(key, stack);
        } else {
            stack.push(KeyWork::Str(KEY_DOUBLE_STAR));
        }
        if idx > 0 {
            stack.push(KeyWork::Char(','));
        }
    }
}

/// Queue comparison operator/operand pairs onto `stack` in reverse source order.
fn push_compare_tail<'a>(ops: &[CmpOp], operands: &'a [Expr], stack: &mut Vec<KeyWork<'a>>) {
    for (&op, cmp) in ops.iter().zip(operands).rev() {
        push_typed(cmp, stack);
        stack.push(KeyWork::CmpOp(op));
    }
}

/// Canonical structural key over a Python expression, ignoring formatting, parens, and quote style.
pub(super) fn expression_key(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    let mut out = KeyBuffer(String::new());
    let mut stack = vec![KeyWork::Expr(expr)];
    while let Some(item) = stack.pop() {
        match item {
            KeyWork::Str(text) => out.0.push_str(text),
            KeyWork::Char(ch) => out.0.push(ch),
            KeyWork::Ident(name) => out.0.push_str(schemas::nfkc_ident(name).as_ref()),
            KeyWork::CmpOp(op) => append_fmt(&mut out, format_args!(",{op:?},")),
            KeyWork::Expr(cur) => expand_expr_key(cur, source, &mut out, &mut stack),
            KeyWork::TupleElt(cur) => expand_tuple_elt_key(cur, source, &mut out, &mut stack),
        }
    }
    Ok(SyntaxValue::Text(out.0.into()))
}

/// Expand literal and access expressions into `out` and `stack`.
fn expand_literal_or_access<'a>(
    expr: ExprRef<'a>,
    out: &mut KeyBuffer,
    stack: &mut Vec<KeyWork<'a>>,
) {
    if let ExprRef::Name(node) = expr {
        out.0.push_str(KEY_NAME_OPEN);
        out.0
            .push_str(schemas::nfkc_ident(node.id.as_str()).as_ref());
        out.0.push(')');
    } else if matches!(expr, ExprRef::NoneLiteral(_)) {
        out.0.push_str(KEY_NONE);
    } else if matches!(expr, ExprRef::EllipsisLiteral(_)) {
        out.0.push_str(KEY_ELLIPSIS);
    } else if let ExprRef::BooleanLiteral(node) = expr {
        out.0.push_str(if node.value {
            KEY_BOOL_TRUE
        } else {
            KEY_BOOL_FALSE
        });
    } else if let ExprRef::NumberLiteral(node) = expr {
        match &node.value {
            Number::Int(val) => append_fmt(out, format_args!("Int({val})")),
            Number::Float(val) => append_fmt(out, format_args!("Float({:x})", val.to_bits())),
            Number::Complex { real, imag } => append_fmt(
                out,
                format_args!("Complex({:x},{:x})", real.to_bits(), imag.to_bits()),
            ),
        }
    } else if let ExprRef::StringLiteral(node) = expr {
        let text = node.value.to_str();
        append_fmt(out, format_args!("Str({}:{text})", text.len()));
    } else if let ExprRef::BytesLiteral(node) = expr {
        out.0.push_str(KEY_BYTES_OPEN);
        for part in &node.value {
            write_bytes_part(part.as_slice(), out);
        }
        out.0.push(')');
    } else if let ExprRef::Attribute(node) = expr {
        out.0.push_str(KEY_ATTR_OPEN);
        stack.push(KeyWork::Char(')'));
        stack.push(KeyWork::Ident(node.attr.as_str()));
        stack.push(KeyWork::Char('.'));
        stack.push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
    } else if let ExprRef::Subscript(node) = expr {
        out.0.push_str(KEY_SUB_OPEN);
        stack.push(KeyWork::Str(KEY_SUB_CLOSE));
        stack.push(KeyWork::Expr(ExprRef::from(node.slice.as_ref())));
        stack.push(KeyWork::Char('['));
        stack.push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
    } else if let ExprRef::Slice(node) = expr {
        out.0.push_str(KEY_SLICE_OPEN);
        stack.push(KeyWork::Char(')'));
        if let Some(step) = &node.step {
            stack.push(KeyWork::Expr(ExprRef::from(step.as_ref())));
        }
        stack.push(KeyWork::Char(':'));
        if let Some(upper) = &node.upper {
            stack.push(KeyWork::Expr(ExprRef::from(upper.as_ref())));
        }
        stack.push(KeyWork::Char(':'));
        if let Some(lower) = &node.lower {
            stack.push(KeyWork::Expr(ExprRef::from(lower.as_ref())));
        }
    } else {
        // Other expression variants are handled by `expand_expr_key`.
    }
}

/// Expand operator, comparison, call, and collection expressions into `out` and `stack`.
fn expand_compound_expr<'a>(expr: ExprRef<'a>, out: &mut KeyBuffer, stack: &mut Vec<KeyWork<'a>>) {
    if let ExprRef::UnaryOp(node) = expr {
        append_fmt(out, format_args!("Un({:?},", node.op));
        stack.push(KeyWork::Char(')'));
        stack.push(KeyWork::Expr(ExprRef::from(node.operand.as_ref())));
    } else if let ExprRef::BinOp(node) = expr {
        append_fmt(out, format_args!("Bin({:?},", node.op));
        stack.push(KeyWork::Char(')'));
        stack.push(KeyWork::Expr(ExprRef::from(node.right.as_ref())));
        stack.push(KeyWork::Char(','));
        stack.push(KeyWork::Expr(ExprRef::from(node.left.as_ref())));
    } else if let ExprRef::BoolOp(node) = expr {
        append_fmt(out, format_args!("Bool({:?},", node.op));
        stack.push(KeyWork::Char(')'));
        push_expr_list(&node.values, stack);
    } else if let ExprRef::Compare(node) = expr {
        out.0.push_str(KEY_CMP_OPEN);
        stack.push(KeyWork::Char(')'));
        push_compare_tail(&node.ops, node.operands.get(1..).unwrap_or_default(), stack);
        if let Some(first) = node.operands.first() {
            stack.push(KeyWork::Expr(ExprRef::from(first)));
        }
    } else if let ExprRef::Call(node) = expr {
        out.0.push_str(KEY_CALL_OPEN);
        stack.push(KeyWork::Str(KEY_SUB_CLOSE));
        push_keywords(&node.arguments.keywords, stack);
        stack.push(KeyWork::Char(';'));
        push_expr_list(&node.arguments.args, stack);
        stack.push(KeyWork::Char('['));
        stack.push(KeyWork::Expr(ExprRef::from(node.func.as_ref())));
    } else if let ExprRef::Tuple(node) = expr {
        out.0.push_str(KEY_TUPLE_OPEN);
        stack.push(KeyWork::Char(')'));
        push_tuple_elts(&node.elts, stack);
    } else if let ExprRef::List(node) = expr {
        out.0.push_str(KEY_LIST_OPEN);
        stack.push(KeyWork::Char(')'));
        push_expr_list(&node.elts, stack);
    } else if let ExprRef::Set(node) = expr {
        out.0.push_str(KEY_SET_OPEN);
        stack.push(KeyWork::Char(')'));
        push_expr_list(&node.elts, stack);
    } else if let ExprRef::Dict(node) = expr {
        out.0.push_str(KEY_DICT_OPEN);
        stack.push(KeyWork::Char(')'));
        push_dict_items(&node.items, stack);
    } else {
        // Other expression variants are handled by `expand_expr_key`.
    }
}

/// Expand one tuple element expression, canonicalizing numeric, boolean, and unary-numeric literals.
fn expand_tuple_elt_key<'a>(
    expr: ExprRef<'a>,
    source: SourceText<'_>,
    out: &mut KeyBuffer,
    stack: &mut Vec<KeyWork<'a>>,
) {
    if matches!(
        expr,
        ExprRef::NumberLiteral(_) | ExprRef::BooleanLiteral(_) | ExprRef::UnaryOp(_)
    ) && let Ok(order) = super::facts::numeric_order_text(AnyNodeRef::from(expr))
    {
        append_fmt(out, format_args!("Num({order})"));
        return;
    }
    expand_expr_key(expr, source, out, stack);
}

/// Expand one Python expression node onto `out` and `stack`.
fn expand_expr_key<'a>(
    expr: ExprRef<'a>,
    source: SourceText<'_>,
    out: &mut KeyBuffer,
    stack: &mut Vec<KeyWork<'a>>,
) {
    match expr {
        ExprRef::Name(_)
        | ExprRef::NoneLiteral(_)
        | ExprRef::EllipsisLiteral(_)
        | ExprRef::BooleanLiteral(_)
        | ExprRef::NumberLiteral(_)
        | ExprRef::StringLiteral(_)
        | ExprRef::BytesLiteral(_)
        | ExprRef::Attribute(_)
        | ExprRef::Subscript(_)
        | ExprRef::Slice(_) => expand_literal_or_access(expr, out, stack),
        ExprRef::UnaryOp(_)
        | ExprRef::BinOp(_)
        | ExprRef::BoolOp(_)
        | ExprRef::Compare(_)
        | ExprRef::Call(_)
        | ExprRef::Tuple(_)
        | ExprRef::List(_)
        | ExprRef::Set(_)
        | ExprRef::Dict(_) => expand_compound_expr(expr, out, stack),
        ExprRef::Starred(node) => {
            out.0.push_str(KEY_STAR_OPEN);
            stack.push(KeyWork::Char(')'));
            push_typed(&node.value, stack);
        }
        ExprRef::If(node) => {
            out.0.push_str(KEY_IF_OPEN);
            stack.push(KeyWork::Char(')'));
            push_typed(&node.orelse, stack);
            stack.push(KeyWork::Char(':'));
            push_typed(&node.body, stack);
            stack.push(KeyWork::Char('?'));
            push_typed(&node.test, stack);
        }
        ExprRef::Await(node) => {
            out.0.push_str(KEY_AWAIT_OPEN);
            stack.push(KeyWork::Char(')'));
            push_typed(&node.value, stack);
        }
        ExprRef::Named(node) => {
            out.0.push_str(KEY_NAMED_OPEN);
            stack.push(KeyWork::Char(')'));
            push_typed(&node.value, stack);
            stack.push(KeyWork::Str(KEY_WALRUS));
            push_typed(&node.target, stack);
        }
        ExprRef::Yield(node) => {
            out.0.push_str(KEY_YIELD_OPEN);
            stack.push(KeyWork::Char(')'));
            if let Some(val) = &node.value {
                push_typed(val, stack);
            }
        }
        ExprRef::YieldFrom(node) => {
            out.0.push_str(KEY_YIELD_FROM_OPEN);
            stack.push(KeyWork::Char(')'));
            push_typed(&node.value, stack);
        }
        ExprRef::Lambda(_)
        | ExprRef::ListComp(_)
        | ExprRef::SetComp(_)
        | ExprRef::DictComp(_)
        | ExprRef::Generator(_)
        | ExprRef::FString(_)
        | ExprRef::TString(_)
        | ExprRef::IpyEscapeCommand(_) => {
            let start = usize::from(expr.range().start());
            let end = usize::from(expr.range().end());
            out.0.push_str(KEY_RAW_OPEN);
            out.0.push_str(source.0.get(start..end).unwrap_or_default());
            out.0.push(')');
        }
    }
}
