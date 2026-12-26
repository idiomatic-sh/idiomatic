//! Canonical structural expression key (`SyntaxProperty::ExpressionKey`) for `ruff_tree`.

use super::super::constants::{
    KEY_ATTR_OPEN, KEY_AWAIT_OPEN, KEY_BOOL_FALSE, KEY_BOOL_TRUE, KEY_BYTES_OPEN, KEY_CALL_OPEN,
    KEY_CMP_OPEN, KEY_DICT_OPEN, KEY_DOUBLE_STAR, KEY_ELLIPSIS, KEY_IF_OPEN, KEY_LIST_OPEN,
    KEY_NAMED_OPEN, KEY_NAME_OPEN, KEY_NONE, KEY_RAW_OPEN, KEY_SET_OPEN, KEY_SLICE_OPEN,
    KEY_STAR_OPEN, KEY_SUB_CLOSE, KEY_SUB_OPEN, KEY_TUPLE_OPEN, KEY_WALRUS, KEY_YIELD_FROM_OPEN,
    KEY_YIELD_OPEN,
};
use super::super::schemas;
use super::super::types::{FactMiss, KeyBuffer, SourceText};
use core::fmt::{Arguments, Write as _};
use ruff_python_ast::{AnyNodeRef, Expr, ExprRef, Number};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Append formatted text into `out` (infallible on `String`).
fn append_fmt(out: &mut KeyBuffer, args: Arguments<'_>) {
    if let Err(err) = out.0.write_fmt(args) {
        debug_assert!(
            !err.to_string().is_empty(),
            "String fmt::Write never fails"
        );
    }
}

/// Canonical structural key over a Python expression, ignoring formatting, parens, and quote style.
pub(super) fn expression_key(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    let mut out = KeyBuffer::default();
    write_expr_key(expr, source, &mut out);
    Ok(SyntaxValue::Text(out.0.into()))
}

/// Append a comma-separated sequence of expression keys into `out`.
fn write_expr_list(exprs: &[Expr], source: SourceText<'_>, out: &mut KeyBuffer) {
    for (idx, item) in exprs.iter().enumerate() {
        if idx > 0 {
            out.0.push(',');
        }
        write_expr_key(ExprRef::from(item), source, out);
    }
}

/// Append canonical key for literal and access expressions.
fn write_literal_or_access_key(expr: ExprRef<'_>, source: SourceText<'_>, out: &mut KeyBuffer) {
    if let ExprRef::Name(node) = expr {
        out.0.push_str(KEY_NAME_OPEN);
        out.0.push_str(schemas::nfkc_ident(node.id.as_str()).as_ref());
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
            for byte in part.as_slice() {
                append_fmt(out, format_args!("{byte:02x}"));
            }
        }
        out.0.push(')');
    } else if let ExprRef::Attribute(node) = expr {
        out.0.push_str(KEY_ATTR_OPEN);
        write_expr_key(ExprRef::from(node.value.as_ref()), source, out);
        out.0.push('.');
        out.0.push_str(schemas::nfkc_ident(node.attr.as_str()).as_ref());
        out.0.push(')');
    } else if let ExprRef::Subscript(node) = expr {
        out.0.push_str(KEY_SUB_OPEN);
        write_expr_key(ExprRef::from(node.value.as_ref()), source, out);
        out.0.push('[');
        write_expr_key(ExprRef::from(node.slice.as_ref()), source, out);
        out.0.push_str(KEY_SUB_CLOSE);
    } else if let ExprRef::Slice(node) = expr {
        out.0.push_str(KEY_SLICE_OPEN);
        if let Some(lower) = &node.lower {
            write_expr_key(ExprRef::from(lower.as_ref()), source, out);
        }
        out.0.push(':');
        if let Some(upper) = &node.upper {
            write_expr_key(ExprRef::from(upper.as_ref()), source, out);
        }
        out.0.push(':');
        if let Some(step) = &node.step {
            write_expr_key(ExprRef::from(step.as_ref()), source, out);
        }
        out.0.push(')');
    } else {
        // Other expression variants are handled by `write_expr_key`.
    }
}

/// Append canonical key for operator, comparison, call, and collection expressions.
fn write_compound_expr_key(expr: ExprRef<'_>, source: SourceText<'_>, out: &mut KeyBuffer) {
    if let ExprRef::UnaryOp(node) = expr {
        append_fmt(out, format_args!("Un({:?},", node.op));
        write_expr_key(ExprRef::from(node.operand.as_ref()), source, out);
        out.0.push(')');
    } else if let ExprRef::BinOp(node) = expr {
        append_fmt(out, format_args!("Bin({:?},", node.op));
        write_expr_key(ExprRef::from(node.left.as_ref()), source, out);
        out.0.push(',');
        write_expr_key(ExprRef::from(node.right.as_ref()), source, out);
        out.0.push(')');
    } else if let ExprRef::BoolOp(node) = expr {
        append_fmt(out, format_args!("Bool({:?},", node.op));
        write_expr_list(&node.values, source, out);
        out.0.push(')');
    } else if let ExprRef::Compare(node) = expr {
        out.0.push_str(KEY_CMP_OPEN);
        if let Some(first) = node.operands.first() {
            write_expr_key(ExprRef::from(first), source, out);
        }
        for (op, cmp) in node
            .ops
            .iter()
            .zip(node.operands.get(1..).unwrap_or_default())
        {
            append_fmt(out, format_args!(",{op:?},"));
            write_expr_key(ExprRef::from(cmp), source, out);
        }
        out.0.push(')');
    } else if let ExprRef::Call(node) = expr {
        out.0.push_str(KEY_CALL_OPEN);
        write_expr_key(ExprRef::from(node.func.as_ref()), source, out);
        out.0.push('[');
        write_expr_list(&node.arguments.args, source, out);
        out.0.push(';');
        for (idx, kw) in node.arguments.keywords.iter().enumerate() {
            if idx > 0 {
                out.0.push(',');
            }
            if let Some(arg) = &kw.arg {
                out.0.push_str(schemas::nfkc_ident(arg.as_str()).as_ref());
                out.0.push('=');
            } else {
                out.0.push_str(KEY_DOUBLE_STAR);
            }
            write_expr_key(ExprRef::from(&kw.value), source, out);
        }
        out.0.push_str(KEY_SUB_CLOSE);
    } else if let ExprRef::Tuple(node) = expr {
        out.0.push_str(KEY_TUPLE_OPEN);
        write_expr_list(&node.elts, source, out);
        out.0.push(')');
    } else if let ExprRef::List(node) = expr {
        out.0.push_str(KEY_LIST_OPEN);
        write_expr_list(&node.elts, source, out);
        out.0.push(')');
    } else if let ExprRef::Set(node) = expr {
        out.0.push_str(KEY_SET_OPEN);
        write_expr_list(&node.elts, source, out);
        out.0.push(')');
    } else if let ExprRef::Dict(node) = expr {
        out.0.push_str(KEY_DICT_OPEN);
        for (idx, item) in node.items.iter().enumerate() {
            if idx > 0 {
                out.0.push(',');
            }
            if let Some(key) = &item.key {
                write_expr_key(ExprRef::from(key), source, out);
            } else {
                out.0.push_str(KEY_DOUBLE_STAR);
            }
            out.0.push(':');
            write_expr_key(ExprRef::from(&item.value), source, out);
        }
        out.0.push(')');
    } else {
        // Other expression variants are handled by `write_expr_key`.
    }
}

/// Append a canonical structural representation of `expr` into `out`.
fn write_expr_key(expr: ExprRef<'_>, source: SourceText<'_>, out: &mut KeyBuffer) {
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
        | ExprRef::Slice(_) => write_literal_or_access_key(expr, source, out),
        ExprRef::UnaryOp(_)
        | ExprRef::BinOp(_)
        | ExprRef::BoolOp(_)
        | ExprRef::Compare(_)
        | ExprRef::Call(_)
        | ExprRef::Tuple(_)
        | ExprRef::List(_)
        | ExprRef::Set(_)
        | ExprRef::Dict(_) => write_compound_expr_key(expr, source, out),
        ExprRef::Starred(node) => {
            out.0.push_str(KEY_STAR_OPEN);
            write_expr_key(ExprRef::from(node.value.as_ref()), source, out);
            out.0.push(')');
        }
        ExprRef::If(node) => {
            out.0.push_str(KEY_IF_OPEN);
            write_expr_key(ExprRef::from(node.test.as_ref()), source, out);
            out.0.push('?');
            write_expr_key(ExprRef::from(node.body.as_ref()), source, out);
            out.0.push(':');
            write_expr_key(ExprRef::from(node.orelse.as_ref()), source, out);
            out.0.push(')');
        }
        ExprRef::Await(node) => {
            out.0.push_str(KEY_AWAIT_OPEN);
            write_expr_key(ExprRef::from(node.value.as_ref()), source, out);
            out.0.push(')');
        }
        ExprRef::Named(node) => {
            out.0.push_str(KEY_NAMED_OPEN);
            write_expr_key(ExprRef::from(node.target.as_ref()), source, out);
            out.0.push_str(KEY_WALRUS);
            write_expr_key(ExprRef::from(node.value.as_ref()), source, out);
            out.0.push(')');
        }
        ExprRef::Yield(node) => {
            out.0.push_str(KEY_YIELD_OPEN);
            if let Some(val) = &node.value {
                write_expr_key(ExprRef::from(val.as_ref()), source, out);
            }
            out.0.push(')');
        }
        ExprRef::YieldFrom(node) => {
            out.0.push_str(KEY_YIELD_FROM_OPEN);
            write_expr_key(ExprRef::from(node.value.as_ref()), source, out);
            out.0.push(')');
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
