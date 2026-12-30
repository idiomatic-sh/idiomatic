//! Canonical structural expression key (`SyntaxProperty::ExpressionKey`) for `ruff_tree`.

use super::super::constants::{
    HEX_DIGITS, KEY_ATTR_OPEN, KEY_AWAIT_OPEN, KEY_BOOL_FALSE, KEY_BOOL_TRUE, KEY_BYTES_OPEN,
    KEY_CALL_OPEN, KEY_CMP_OPEN, KEY_DICT_OPEN, KEY_DOUBLE_STAR, KEY_ELLIPSIS, KEY_IF_OPEN,
    KEY_LIST_OPEN, KEY_NAME_OPEN, KEY_NAMED_OPEN, KEY_NONE, KEY_RAW_OPEN, KEY_SET_OPEN,
    KEY_SLICE_OPEN, KEY_STAR_OPEN, KEY_SUB_CLOSE, KEY_SUB_OPEN, KEY_TUPLE_OPEN, KEY_WALRUS,
    KEY_YIELD_FROM_OPEN, KEY_YIELD_OPEN,
};
use super::super::schemas;
use super::super::types::{FactMiss, IdentSlice, SourceText, TextScratch};
use core::fmt::{Arguments, Write as _};
use ruff_python_ast::{AnyNodeRef, CmpOp, DictItem, Expr, ExprRef, Keyword, Number};
use ruff_text_size::Ranged as _;
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;

/// Static ASCII delimiter fragment emitted during structural expression-key encoding.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct StaticDelim(&'static str);

/// Single ASCII delimiter character emitted during structural expression-key encoding.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct DelimChar(char);

/// Deferred token or sub-expression queued onto the iterative key-serialization worklist.
enum KeyWork<'a> {
    /// Serialize this Python expression node preserving distinct numeric/boolean types.
    Expr(ExprRef<'a>),
    /// Emit a static delimiter string.
    Str(StaticDelim),
    /// Emit a single static ASCII delimiter character.
    Char(DelimChar),
    /// Emit an NFKC-normalized identifier text.
    Ident(IdentSlice<'a>),
    /// Emit a formatted comparison operator separator `,Op,`.
    CmpOp(CmpOp),
}

/// Zero-alloc leaf expression writer pairing the target AST node with caller's scratch buffer.
struct LeafKeyWriter<'a, 'buf> {
    /// Candidate leaf expression node.
    expr: ExprRef<'a>,
    /// Reusable output scratch buffer.
    out: &'buf mut TextScratch,
}

impl LeafKeyWriter<'_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    #[inline]
    fn push_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(
                matches!(err, core::fmt::Error),
                "String fmt::Write never fails"
            );
        }
    }

    /// Append lowercase hex-encoded bytes for one `BytesLiteral` part into `self.out`.
    #[inline]
    fn push_bytes_part(&mut self, part: ByteSlice<'_>) {
        for &byte in <&[u8]>::from(part) {
            let hi = usize::from(byte >> 4_u8);
            let lo = usize::from(byte & 0x0f_u8);
            if let (Some(&high), Some(&low)) = (HEX_DIGITS.get(hi), HEX_DIGITS.get(lo)) {
                self.out.0.push(char::from(high));
                self.out.0.push(char::from(low));
            }
        }
    }

    /// Serialize `self.expr` directly into `self.out` if it is a terminal leaf expression.
    fn write_leaf(&mut self) -> Flag {
        if let ExprRef::Name(node) = self.expr {
            self.out.0.push_str(KEY_NAME_OPEN);
            self.out
                .0
                .push_str(schemas::nfkc_ident(node.id.as_str()).as_ref());
            self.out.0.push(')');
            Flag::Raised
        } else if matches!(self.expr, ExprRef::NoneLiteral(_)) {
            self.out.0.push_str(KEY_NONE);
            Flag::Raised
        } else if matches!(self.expr, ExprRef::EllipsisLiteral(_)) {
            self.out.0.push_str(KEY_ELLIPSIS);
            Flag::Raised
        } else if let ExprRef::BooleanLiteral(node) = self.expr {
            self.out.0.push_str(if node.value {
                KEY_BOOL_TRUE
            } else {
                KEY_BOOL_FALSE
            });
            Flag::Raised
        } else if let ExprRef::NumberLiteral(node) = self.expr {
            match &node.value {
                Number::Int(val) => self.push_fmt(format_args!("Int({val})")),
                Number::Float(val) => self.push_fmt(format_args!("Float({:x})", val.to_bits())),
                Number::Complex { real, imag } => self.push_fmt(format_args!(
                    "Complex({:x},{:x})",
                    real.to_bits(),
                    imag.to_bits()
                )),
            }
            Flag::Raised
        } else if let ExprRef::StringLiteral(node) = self.expr {
            let text = node.value.to_str();
            self.push_fmt(format_args!("Str({}:{text})", text.len()));
            Flag::Raised
        } else if let ExprRef::BytesLiteral(node) = self.expr {
            self.out.0.push_str(KEY_BYTES_OPEN);
            for part in &node.value {
                self.push_bytes_part(ByteSlice::from(part.as_slice()));
            }
            self.out.0.push(')');
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Cohesive iterative serializer building a canonical structural expression key.
struct KeyBuilder<'a, 'src, 'buf> {
    /// Source slice used for raw fallback formatting of non-structural expressions.
    source: SourceText<'src>,
    /// Reusable output buffer accumulating the canonical expression key.
    out: &'buf mut TextScratch,
    /// Worklist of pending delimiters, tokens, and child expressions.
    stack: Vec<KeyWork<'a>>,
}

impl<'a> KeyBuilder<'a, '_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(
                matches!(err, core::fmt::Error),
                "String fmt::Write never fails"
            );
        }
    }

    /// Queue a comma-separated sequence of typed expressions onto `self.stack` in reverse source order.
    fn push_expr_list(&mut self, exprs: &'a [Expr]) {
        for (idx, item) in exprs.iter().enumerate().rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(item)));
            if idx > 0 {
                self.stack.push(KeyWork::Char(DelimChar(',')));
            }
        }
    }

    /// Queue comma-separated keyword arguments onto `self.stack` in reverse source order.
    fn push_keywords(&mut self, keywords: &'a [Keyword]) {
        for (idx, kw) in keywords.iter().enumerate().rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(&kw.value)));
            if let Some(arg) = &kw.arg {
                self.stack.push(KeyWork::Char(DelimChar('=')));
                self.stack.push(KeyWork::Ident(IdentSlice(arg.as_str())));
            } else {
                self.stack.push(KeyWork::Str(StaticDelim(KEY_DOUBLE_STAR)));
            }
            if idx > 0 {
                self.stack.push(KeyWork::Char(DelimChar(',')));
            }
        }
    }

    /// Queue comma-separated dict key/value entries onto `self.stack` in reverse source order.
    fn push_dict_items(&mut self, items: &'a [DictItem]) {
        for (idx, item) in items.iter().enumerate().rev() {
            self.stack.push(KeyWork::Expr(ExprRef::from(&item.value)));
            self.stack.push(KeyWork::Char(DelimChar(':')));
            if let Some(key) = &item.key {
                self.stack.push(KeyWork::Expr(ExprRef::from(key)));
            } else {
                self.stack.push(KeyWork::Str(StaticDelim(KEY_DOUBLE_STAR)));
            }
            if idx > 0 {
                self.stack.push(KeyWork::Char(DelimChar(',')));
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
        if (LeafKeyWriter {
            expr,
            out: self.out,
        })
        .write_leaf()
            == Flag::Raised
        {
            return;
        }
        if let ExprRef::Attribute(node) = expr {
            self.out.0.push_str(KEY_ATTR_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.stack
                .push(KeyWork::Ident(IdentSlice(node.attr.as_str())));
            self.stack.push(KeyWork::Char(DelimChar('.')));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
        } else if let ExprRef::Subscript(node) = expr {
            self.out.0.push_str(KEY_SUB_OPEN);
            self.stack.push(KeyWork::Str(StaticDelim(KEY_SUB_CLOSE)));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.slice.as_ref())));
            self.stack.push(KeyWork::Char(DelimChar('[')));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
        } else if let ExprRef::Slice(node) = expr {
            self.out.0.push_str(KEY_SLICE_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            if let Some(step) = &node.step {
                self.stack.push(KeyWork::Expr(ExprRef::from(step.as_ref())));
            }
            self.stack.push(KeyWork::Char(DelimChar(':')));
            if let Some(upper) = &node.upper {
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(upper.as_ref())));
            }
            self.stack.push(KeyWork::Char(DelimChar(':')));
            if let Some(lower) = &node.lower {
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(lower.as_ref())));
            }
        } else {
            // Other expression variants are dispatched by `write_expression_key`.
        }
    }

    /// Expand operator, comparison, call, and collection expressions into `self.out` and `self.stack`.
    fn expand_compound_expr(&mut self, expr: ExprRef<'a>) {
        if let ExprRef::UnaryOp(node) = expr {
            self.append_fmt(format_args!("Un({:?},", node.op));
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.operand.as_ref())));
        } else if let ExprRef::BinOp(node) = expr {
            self.append_fmt(format_args!("Bin({:?},", node.op));
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.right.as_ref())));
            self.stack.push(KeyWork::Char(DelimChar(',')));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.left.as_ref())));
        } else if let ExprRef::BoolOp(node) = expr {
            self.append_fmt(format_args!("Bool({:?},", node.op));
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.push_expr_list(&node.values);
        } else if let ExprRef::Compare(node) = expr {
            self.out.0.push_str(KEY_CMP_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            if let Some(tail) = node.operands.get(1..) {
                self.push_compare_tail(&node.ops, tail);
            }
            if let Some(first) = node.operands.first() {
                self.stack.push(KeyWork::Expr(ExprRef::from(first)));
            }
        } else if let ExprRef::Call(node) = expr {
            self.out.0.push_str(KEY_CALL_OPEN);
            self.stack.push(KeyWork::Str(StaticDelim(KEY_SUB_CLOSE)));
            self.push_keywords(&node.arguments.keywords);
            self.stack.push(KeyWork::Char(DelimChar(';')));
            self.push_expr_list(&node.arguments.args);
            self.stack.push(KeyWork::Char(DelimChar('[')));
            self.stack
                .push(KeyWork::Expr(ExprRef::from(node.func.as_ref())));
        } else if let ExprRef::Tuple(node) = expr {
            self.out.0.push_str(KEY_TUPLE_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.push_expr_list(&node.elts);
        } else if let ExprRef::List(node) = expr {
            self.out.0.push_str(KEY_LIST_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.push_expr_list(&node.elts);
        } else if let ExprRef::Set(node) = expr {
            self.out.0.push_str(KEY_SET_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.push_expr_list(&node.elts);
        } else if let ExprRef::Dict(node) = expr {
            self.out.0.push_str(KEY_DICT_OPEN);
            self.stack.push(KeyWork::Char(DelimChar(')')));
            self.push_dict_items(&node.items);
        } else {
            // Other expression variants are dispatched by `write_expression_key`.
        }
    }

    /// Expand starred, conditional, await, walrus, yield, and raw-source expressions.
    fn expand_other_expr(&mut self, expr: ExprRef<'a>) {
        match expr {
            ExprRef::Starred(node) => {
                self.out.0.push_str(KEY_STAR_OPEN);
                self.stack.push(KeyWork::Char(DelimChar(')')));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
            }
            ExprRef::If(node) => {
                self.out.0.push_str(KEY_IF_OPEN);
                self.stack.push(KeyWork::Char(DelimChar(')')));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.orelse.as_ref())));
                self.stack.push(KeyWork::Char(DelimChar(':')));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.body.as_ref())));
                self.stack.push(KeyWork::Char(DelimChar('?')));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.test.as_ref())));
            }
            ExprRef::Await(node) => {
                self.out.0.push_str(KEY_AWAIT_OPEN);
                self.stack.push(KeyWork::Char(DelimChar(')')));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
            }
            ExprRef::Named(node) => {
                self.out.0.push_str(KEY_NAMED_OPEN);
                self.stack.push(KeyWork::Char(DelimChar(')')));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.value.as_ref())));
                self.stack.push(KeyWork::Str(StaticDelim(KEY_WALRUS)));
                self.stack
                    .push(KeyWork::Expr(ExprRef::from(node.target.as_ref())));
            }
            ExprRef::Yield(node) => {
                self.out.0.push_str(KEY_YIELD_OPEN);
                self.stack.push(KeyWork::Char(DelimChar(')')));
                if let Some(val) = &node.value {
                    self.stack.push(KeyWork::Expr(ExprRef::from(val.as_ref())));
                }
            }
            ExprRef::YieldFrom(node) => {
                self.out.0.push_str(KEY_YIELD_FROM_OPEN);
                self.stack.push(KeyWork::Char(DelimChar(')')));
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
                self.out.0.push_str(KEY_RAW_OPEN);
                if let Some(slice) = self.source.0.get(start..end) {
                    self.out.0.push_str(slice);
                }
                self.out.0.push(')');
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
pub(super) fn write_expression_key(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    out: &mut TextScratch,
) -> Result<(), FactMiss> {
    let expr = node.as_expr_ref().ok_or(FactMiss::Inapplicable)?;
    out.0.clear();
    if (LeafKeyWriter { expr, out }).write_leaf() == Flag::Raised {
        return Ok(());
    }
    let mut stack = Vec::with_capacity(16);
    stack.push(KeyWork::Expr(expr));
    let mut builder = KeyBuilder { source, out, stack };
    while let Some(item) = builder.stack.pop() {
        match item {
            KeyWork::Str(text) => builder.out.0.push_str(text.0),
            KeyWork::Char(ch) => builder.out.0.push(ch.0),
            KeyWork::Ident(name) => builder.out.0.push_str(schemas::nfkc_ident(name.0).as_ref()),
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
    let mut out = TextScratch(String::with_capacity(64));
    write_expression_key(node, source, &mut out)?;
    Ok(SyntaxValue::Text(out.0.into()))
}
