//! Canonical structural expression key (`SyntaxProperty::ExpressionKey`) for `ruff_tree`.

use super::super::constants::{
    KEY_ATTR_OPEN, KEY_AWAIT_OPEN, KEY_BOOL_FALSE, KEY_BOOL_TRUE, KEY_BYTES_OPEN, KEY_CALL_OPEN,
    KEY_CMP_OPEN, KEY_DICT_OPEN, KEY_DOUBLE_STAR, KEY_ELLIPSIS, KEY_IF_OPEN, KEY_LIST_OPEN,
    KEY_NAME_OPEN, KEY_NAMED_OPEN, KEY_NONE, KEY_RAW_OPEN, KEY_SET_OPEN, KEY_SLICE_OPEN,
    KEY_STAR_OPEN, KEY_SUB_CLOSE, KEY_SUB_OPEN, KEY_TUPLE_OPEN, KEY_WALRUS, KEY_YIELD_FROM_OPEN,
    KEY_YIELD_OPEN,
};
use super::super::schemas;
use super::super::types::{FactMiss, SourceText};
use core::fmt::{Arguments, Write as _};
use ruff_python_ast::{AnyNodeRef, CmpOp, DictItem, Expr, ExprRef, Keyword, Number};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Lowercase hexadecimal ASCII table for encoding byte literals without `fmt::Write`.
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Deferred token or sub-expression queued onto the iterative key-serialization worklist.
enum KeyWork<'a> {
    /// Serialize this Python expression node preserving distinct numeric/boolean types.
    Expr(ExprRef<'a>),
    /// Emit a static delimiter string.
    Str(&'static str),
    /// Emit a single static ASCII delimiter character.
    Char(char),
    /// Emit an NFKC-normalized identifier text.
    Ident(&'a str),
    /// Emit a formatted comparison operator separator `,Op,`.
    CmpOp(CmpOp),
}

/// Cohesive iterative serializer building a canonical structural expression key.
struct KeyBuilder<'a, 'src, 'buf> {
    /// Source slice used for raw fallback formatting of non-structural expressions.
    source: SourceText<'src>,
    /// Reusable output buffer accumulating the canonical expression key.
    out: &'buf mut String,
    /// Worklist of pending delimiters, tokens, and child expressions.
    stack: Vec<KeyWork<'a>>,
}

/// Append formatted text into `out` (infallible on `String`).
#[inline]
fn push_fmt(out: &mut String, args: Arguments<'_>) {
    if let Err(err) = out.write_fmt(args) {
        debug_assert!(
            matches!(err, core::fmt::Error),
            "String fmt::Write never fails"
        );
    }
}

/// Append lowercase hex-encoded bytes for one `BytesLiteral` part into `out`.
#[inline]
fn push_bytes_part(out: &mut String, part: &[u8]) {
    for &byte in part {
        let hi = usize::from(byte >> 4_u8);
        let lo = usize::from(byte & 0x0f_u8);
        if let (Some(&high), Some(&low)) = (HEX_DIGITS.get(hi), HEX_DIGITS.get(lo)) {
            out.push(char::from(high));
            out.push(char::from(low));
        }
    }
}

/// Serialize a terminal leaf expression directly into `out` without allocating a worklist stack.
fn write_leaf_expr(expr: ExprRef<'_>, out: &mut String) -> Flag {
    if let ExprRef::Name(node) = expr {
        out.push_str(KEY_NAME_OPEN);
        out.push_str(schemas::nfkc_ident(node.id.as_str()).as_ref());
        out.push(')');
        Flag::Raised
    } else if matches!(expr, ExprRef::NoneLiteral(_)) {
        out.push_str(KEY_NONE);
        Flag::Raised
    } else if matches!(expr, ExprRef::EllipsisLiteral(_)) {
        out.push_str(KEY_ELLIPSIS);
        Flag::Raised
    } else if let ExprRef::BooleanLiteral(node) = expr {
        out.push_str(if node.value {
            KEY_BOOL_TRUE
        } else {
            KEY_BOOL_FALSE
        });
        Flag::Raised
    } else if let ExprRef::NumberLiteral(node) = expr {
        match &node.value {
            Number::Int(val) => push_fmt(out, format_args!("Int({val})")),
            Number::Float(val) => push_fmt(out, format_args!("Float({:x})", val.to_bits())),
            Number::Complex { real, imag } => push_fmt(
                out,
                format_args!("Complex({:x},{:x})", real.to_bits(), imag.to_bits()),
            ),
        }
        Flag::Raised
    } else if let ExprRef::StringLiteral(node) = expr {
        let text = node.value.to_str();
        push_fmt(out, format_args!("Str({}:{text})", text.len()));
        Flag::Raised
    } else if let ExprRef::BytesLiteral(node) = expr {
        out.push_str(KEY_BYTES_OPEN);
        for part in &node.value {
            push_bytes_part(out, part.as_slice());
        }
        out.push(')');
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl<'a> KeyBuilder<'a, '_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        push_fmt(self.out, args);
    }

    /// Queue a comma-separated sequence of typed expressions onto `self.stack` in reverse source order.
    fn push_expr_list(&mut self, exprs: &'a [Expr]) {
        for (idx, item) in exprs.iter().enumerate().rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(item)));
            if idx > 0 {
                self.stack.push(KeyWork::Char(','));
            }
        }
    }

    /// Queue comma-separated keyword arguments onto `self.stack` in reverse source order.
    fn push_keywords(&mut self, keywords: &'a [Keyword]) {
        for (idx, kw) in keywords.iter().enumerate().rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(&kw.value)));
            if let Some(arg) = &kw.arg {
                self.stack.push(KeyWork::Char('='));
                self.stack.push(KeyWork::Ident(arg.as_str()));
            } else {
                self.stack.push(KeyWork::Str(KEY_DOUBLE_STAR));
            }
            if idx > 0 {
                self.stack.push(KeyWork::Char(','));
            }
        }
    }

    /// Queue comma-separated dict key/value entries onto `self.stack` in reverse source order.
    fn push_dict_items(&mut self, items: &'a [DictItem]) {
        for (idx, item) in items.iter().enumerate().rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(&item.value)));
            self.stack.push(KeyWork::Char(':'));
            if let Some(key) = &item.key {
                self.stack.push(KeyWork::Expr(ExprRef::from(key)));
            } else {
                self.stack.push(KeyWork::Str(KEY_DOUBLE_STAR));
            }
            if idx > 0 {
                self.stack.push(KeyWork::Char(','));
            }
        }
    }

    /// Queue comparison operator/operand pairs onto `self.stack` in reverse source order.
    fn push_compare_tail(&mut self, ops: &[CmpOp], operands: &'a [Expr]) {
        for (&op, cmp) in ops.iter().zip(operands).rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(cmp)));
            self.stack.push(KeyWork::CmpOp(op));
        }
    }

    /// Expand literal and access expressions into `self.out` and `self.stack`.
    fn expand_literal_or_access(&mut self, expr: ExprRef<'a>) {
        if write_leaf_expr(expr, self.out) == Flag::Raised {
            return;
        }
        if let ExprRef::Attribute(node) = expr {
            self.out.push_str(KEY_ATTR_OPEN);
            self.stack.push(KeyWork::Char(')'));
            self.stack.push(KeyWork::Ident(node.attr.as_str()));
            self.stack.push(KeyWork::Char('.'));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
        } else if let ExprRef::Subscript(node) = expr {
            self.out.push_str(KEY_SUB_OPEN);
            self.stack.push(KeyWork::Str(KEY_SUB_CLOSE));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.slice.as_ref())));
            self.stack.push(KeyWork::Char('['));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
        } else if let ExprRef::Slice(node) = expr {
            self.out.push_str(KEY_SLICE_OPEN);
            self.stack.push(KeyWork::Char(')'));
            if let Some(step) = &node.step {
                self.stack.push(KeyWork::Expr(ExprRef::from(step.as_ref())));
            }
            self.stack.push(KeyWork::Char(':'));
            if let Some(upper) = &node.upper {
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(upper.as_ref())));
            }
            self.stack.push(KeyWork::Char(':'));
            if let Some(lower) = &node.lower {
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(lower.as_ref())));
            }
        } else {
            // Other expression variants are dispatched by `expression_key`.
        }
    }

    /// Expand operator, comparison, call, and collection expressions into `self.out` and `self.stack`.
    fn expand_compound_expr(&mut self, expr: ExprRef<'a>) {
        if let ExprRef::UnaryOp(node) = expr {
            self.append_fmt(format_args!("Un({:?},", node.op));
            self.stack.push(KeyWork::Char(')'));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.operand.as_ref())));
        } else if let ExprRef::BinOp(node) = expr {
            self.append_fmt(format_args!("Bin({:?},", node.op));
            self.stack.push(KeyWork::Char(')'));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.right.as_ref())));
            self.stack.push(KeyWork::Char(','));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.left.as_ref())));
        } else if let ExprRef::BoolOp(node) = expr {
            self.append_fmt(format_args!("Bool({:?},", node.op));
            self.stack.push(KeyWork::Char(')'));
            self.push_expr_list(&node.values);
        } else if let ExprRef::Compare(node) = expr {
            self.out.push_str(KEY_CMP_OPEN);
            self.stack.push(KeyWork::Char(')'));
            if let Some(tail) = node.operands.get(1..) {
                self.push_compare_tail(&node.ops, tail);
            }
            if let Some(first) = node.operands.first() {
                self.stack.push(KeyWork::Expr(ExprRef::from(first)));
            }
        } else if let ExprRef::Call(node) = expr {
            self.out.push_str(KEY_CALL_OPEN);
            self.stack.push(KeyWork::Str(KEY_SUB_CLOSE));
            self.push_keywords(&node.arguments.keywords);
            self.stack.push(KeyWork::Char(';'));
            self.push_expr_list(&node.arguments.args);
            self.stack.push(KeyWork::Char('['));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.func.as_ref())));
        } else if let ExprRef::Tuple(node) = expr {
            self.out.push_str(KEY_TUPLE_OPEN);
            self.stack.push(KeyWork::Char(')'));
            self.push_expr_list(&node.elts);
        } else if let ExprRef::List(node) = expr {
            self.out.push_str(KEY_LIST_OPEN);
            self.stack.push(KeyWork::Char(')'));
            self.push_expr_list(&node.elts);
        } else if let ExprRef::Set(node) = expr {
            self.out.push_str(KEY_SET_OPEN);
            self.stack.push(KeyWork::Char(')'));
            self.push_expr_list(&node.elts);
        } else if let ExprRef::Dict(node) = expr {
            self.out.push_str(KEY_DICT_OPEN);
            self.stack.push(KeyWork::Char(')'));
            self.push_dict_items(&node.items);
        } else {
            // Other expression variants are dispatched by `expression_key`.
        }
    }

    /// Expand starred, conditional, await, walrus, yield, and raw-source expressions.
    fn expand_other_expr(&mut self, expr: ExprRef<'a>) {
        match expr {
            ExprRef::Starred(node) => {
                self.out.push_str(KEY_STAR_OPEN);
                self.stack.push(KeyWork::Char(')'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
            }
            ExprRef::If(node) => {
                self.out.push_str(KEY_IF_OPEN);
                self.stack.push(KeyWork::Char(')'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.orelse.as_ref())));
                self.stack.push(KeyWork::Char(':'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.body.as_ref())));
                self.stack.push(KeyWork::Char('?'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.test.as_ref())));
            }
            ExprRef::Await(node) => {
                self.out.push_str(KEY_AWAIT_OPEN);
                self.stack.push(KeyWork::Char(')'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
            }
            ExprRef::Named(node) => {
                self.out.push_str(KEY_NAMED_OPEN);
                self.stack.push(KeyWork::Char(')'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
                self.stack.push(KeyWork::Str(KEY_WALRUS));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.target.as_ref())));
            }
            ExprRef::Yield(node) => {
                self.out.push_str(KEY_YIELD_OPEN);
                self.stack.push(KeyWork::Char(')'));
                if let Some(val) = &node.value {
                    self.stack.push(KeyWork::Expr(ExprRef::from(val.as_ref())));
                }
            }
            ExprRef::YieldFrom(node) => {
                self.out.push_str(KEY_YIELD_FROM_OPEN);
                self.stack.push(KeyWork::Char(')'));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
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
                self.out.push_str(KEY_RAW_OPEN);
                if let Some(slice) = self.source.0.get(start..end) {
                    self.out.push_str(slice);
                }
                self.out.push(')');
            }
            ExprRef::Name(_)
            | ExprRef::NoneLiteral(_)
            | ExprRef::EllipsisLiteral(_)
            | ExprRef::BooleanLiteral(_)
            | ExprRef::NumberLiteral(_)
            | ExprRef::StringLiteral(_)
            | ExprRef::BytesLiteral(_)
            | ExprRef::Attribute(_)
            | ExprRef::Subscript(_)
            | ExprRef::Slice(_)
            | ExprRef::UnaryOp(_)
            | ExprRef::BinOp(_)
            | ExprRef::BoolOp(_)
            | ExprRef::Compare(_)
            | ExprRef::Call(_)
            | ExprRef::Tuple(_)
            | ExprRef::List(_)
            | ExprRef::Set(_)
            | ExprRef::Dict(_) => {}
        }
    }
}

/// Write a canonical structural expression key into caller-owned `out` (zero alloc on leaf expressions).
pub(in super::super) fn write_expression_key(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    out: &mut String,
) -> Result<(), FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    out.clear();
    if write_leaf_expr(expr, out) == Flag::Raised {
        return Ok(());
    }
    let mut stack = Vec::with_capacity(16);
    stack.push(KeyWork::Expr(expr));
    let mut builder = KeyBuilder { source, out, stack };
    while let Some(item) = builder.stack.pop() {
        match item {
            KeyWork::Str(text) => builder.out.push_str(text),
            KeyWork::Char(ch) => builder.out.push(ch),
            KeyWork::Ident(name) => builder.out.push_str(schemas::nfkc_ident(name).as_ref()),
            KeyWork::CmpOp(op) => builder.append_fmt(format_args!(",{op:?},")),
            KeyWork::Expr(cur) => match cur {
                ExprRef::Name(_)
                | ExprRef::NoneLiteral(_)
                | ExprRef::EllipsisLiteral(_)
                | ExprRef::BooleanLiteral(_)
                | ExprRef::NumberLiteral(_)
                | ExprRef::StringLiteral(_)
                | ExprRef::BytesLiteral(_)
                | ExprRef::Attribute(_)
                | ExprRef::Subscript(_)
                | ExprRef::Slice(_) => builder.expand_literal_or_access(cur),
                ExprRef::UnaryOp(_)
                | ExprRef::BinOp(_)
                | ExprRef::BoolOp(_)
                | ExprRef::Compare(_)
                | ExprRef::Call(_)
                | ExprRef::Tuple(_)
                | ExprRef::List(_)
                | ExprRef::Set(_)
                | ExprRef::Dict(_) => builder.expand_compound_expr(cur),
                ExprRef::Starred(_)
                | ExprRef::If(_)
                | ExprRef::Await(_)
                | ExprRef::Named(_)
                | ExprRef::Yield(_)
                | ExprRef::YieldFrom(_)
                | ExprRef::Lambda(_)
                | ExprRef::ListComp(_)
                | ExprRef::SetComp(_)
                | ExprRef::DictComp(_)
                | ExprRef::Generator(_)
                | ExprRef::FString(_)
                | ExprRef::TString(_)
                | ExprRef::IpyEscapeCommand(_) => builder.expand_other_expr(cur),
            },
        }
    }
    Ok(())
}

/// Canonical structural key over a Python expression, ignoring formatting, parens, and quote style.
pub(super) fn expression_key(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut out = String::with_capacity(64);
    write_expression_key(node, source, &mut out)?;
    Ok(SyntaxValue::Text(out.into()))
}
