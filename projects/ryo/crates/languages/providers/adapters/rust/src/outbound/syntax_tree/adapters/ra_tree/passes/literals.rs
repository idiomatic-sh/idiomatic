//! Numeric literal, range, and string literal fact extraction for `ra_tree`.

use super::super::constants::{
    BASES, DECIMAL, EMPTY_TEXT, F32_SUFFIX, F64_SUFFIX, INTEGER_SUFFIXES, UPPER_BASES,
};
use super::super::schemas;
use super::super::types::{
    BorrowedLiteralFact, DecimalEnd, DecodedNumber, DigitsEnd, FactMiss, GreenView, IntegerValue,
    LiteralParts, Notation, NumberValue, NumericForm, NumericSuffix, OrderKey, OwnedFactText,
    Radix, SignedValue, Signedness,
};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::ast::{Expr, Literal, LiteralKind, Pat, RangeItem as _, RangeOp, UnaryOp};
use ra_ap_syntax::{AstNode as _, Edition, NodeOrToken, SyntaxKind, SyntaxNode};
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatOrderValue, FloatPrecision, IntOrderInput, OrderSign, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxFactBytes, SyntaxToken};
use ryo_language::{Flag, NameText, SyntaxProperty};
use std::borrow::Cow;

/// Decode one Rust integer or floating-point literal.
pub(super) fn decode_number(written: LexemeText<'_>) -> Result<DecodedNumber<'_>, FactMiss> {
    let text = written.0;
    let (suffix, value) = if let Some((rest, radix)) = BASES
        .iter()
        .find_map(|(prefix, radix)| Some((text.strip_prefix(prefix)?, Radix(*radix))))
    {
        let end_idx = rest
            .char_indices()
            .find(|(_, ch)| *ch != '_' && !ch.is_digit(radix.0.max(10)))
            .map_or(rest.len(), |(at, _)| at);
        let (digits, suffix) = rest.split_at(end_idx);
        if !suffix.is_empty() && !INTEGER_SUFFIXES.contains(&suffix) {
            return Err(FactMiss::Syntax);
        }
        (
            suffix,
            NumberValue::Integer(parse_integer(LexemeText(digits), radix)?),
        )
    } else {
        let decimal = decimal_end(written);
        let (digits, suffix) = text.split_at(decimal.end.0);
        let value = if decimal.notation == Notation::Integer
            && (suffix.is_empty() || INTEGER_SUFFIXES.contains(&suffix))
        {
            NumberValue::Integer(parse_integer(LexemeText(digits), DECIMAL)?)
        } else {
            NumberValue::Float(parse_float(LexemeText(digits), LexemeText(suffix))?)
        };
        (suffix, value)
    };
    let suffix = if suffix.is_empty() {
        NumericSuffix::Absent
    } else {
        NumericSuffix::Present(NameText::from(suffix))
    };
    Ok(DecodedNumber { value, suffix })
}

/// Decode integer digits in `radix`, ignoring `_`.
fn parse_integer(digits: LexemeText<'_>, radix: Radix) -> Result<IntegerValue, FactMiss> {
    let mut value: u128 = 0;
    let mut counted = Flag::Lowered;
    for ch in digits.0.chars().filter(|ch| *ch != '_') {
        let digit = ch.to_digit(radix.0).ok_or(FactMiss::Syntax)?;
        value = value
            .checked_mul(u128::from(radix.0))
            .ok_or(FactMiss::Overflow)?
            .checked_add(u128::from(digit))
            .ok_or(FactMiss::Overflow)?;
        counted = Flag::Raised;
    }
    match counted {
        Flag::Raised => Ok(IntegerValue(value)),
        Flag::Lowered => Err(FactMiss::Syntax),
    }
}

/// Decode floating-point digits with optional `f32`/`f64` suffix into IEEE-754 bits.
pub(super) fn parse_float(
    digits: LexemeText<'_>,
    suffix: LexemeText<'_>,
) -> Result<FloatBits, FactMiss> {
    let text: Cow<'_, str> = if digits.0.contains('_') {
        Cow::Owned(digits.0.chars().filter(|ch| *ch != '_').collect())
    } else {
        Cow::Borrowed(digits.0)
    };
    if suffix.0 == F32_SUFFIX {
        let Ok(value) = text.parse::<f32>() else {
            return Err(FactMiss::Syntax);
        };
        Ok(FloatBits::from(f64::from(value).to_bits()))
    } else if suffix.0.is_empty() || suffix.0 == F64_SUFFIX {
        let Ok(value) = text.parse::<f64>() else {
            return Err(FactMiss::Syntax);
        };
        Ok(FloatBits::from(value.to_bits()))
    } else {
        Err(FactMiss::Syntax)
    }
}

/// Find where the decimal mantissa and optional exponent end.
fn decimal_end(text: LexemeText<'_>) -> DecimalEnd {
    let bytes = text.0.as_bytes();
    let digits_from = |from| {
        let Some(rest) = bytes.get(from..) else {
            return from;
        };
        from + rest
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || **byte == b'_')
            .count()
    };
    let mut end_idx = digits_from(0);
    let mut notation = Notation::Integer;
    if bytes.get(end_idx) == Some(&b'.') {
        end_idx = digits_from(end_idx + 1);
        notation = Notation::Float;
    }
    if matches!(bytes.get(end_idx), Some(b'e' | b'E')) {
        let signed = end_idx + 1 + usize::from(matches!(bytes.get(end_idx + 1), Some(b'+' | b'-')));
        let after = digits_from(signed);
        if bytes
            .get(signed..after)
            .is_some_and(|exp| exp.iter().any(u8::is_ascii_digit))
        {
            end_idx = after;
            notation = Notation::Float;
        }
    }
    DecimalEnd {
        end: DigitsEnd(end_idx),
        notation,
    }
}

/// Report whether `property` is supported by [`token_fact`] on direct Rust lexical tokens.
pub(in super::super) const fn is_supported_token_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::NumericValue
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extract a lexical fact for a direct literal token (`INT_NUMBER`, `FLOAT_NUMBER`, `STRING`).
pub(in super::super) fn token_fact(
    source: LexemeText<'_>,
    token: SyntaxToken,
    property: SyntaxProperty,
) -> SyntaxValue {
    let start = schemas::u32_to_usize(u32::from(token.span.start));
    let end = schemas::u32_to_usize(u32::from(token.span.end));
    let Some(text) = source.0.get(start..end) else {
        return SyntaxValue::Absent;
    };
    let parsed = Expr::parse(text, Edition::CURRENT);
    if !parsed.errors().is_empty() {
        return SyntaxValue::Absent;
    }
    let Some(Expr::Literal(literal)) = Expr::cast(parsed.syntax_node()) else {
        return SyntaxValue::Absent;
    };
    let result = if property == SyntaxProperty::NumericValue {
        signed_integer(Expr::Literal(literal)).map(|value| SyntaxValue::Number(value.0.into()))
    } else if property == SyntaxProperty::NumericOrder {
        numeric_order(Expr::Literal(literal))
    } else if matches!(
        property,
        SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
    ) {
        literal_fact(LexemeText(text), property, &literal.kind())
    } else {
        return SyntaxValue::Absent;
    };
    result.unwrap_or(SyntaxValue::Absent)
}

/// Split a Rust `INT_NUMBER` lexeme into digits and suffix without heap allocation.
fn split_int_parts(text: LexemeText<'_>) -> Result<LiteralParts<'_>, FactMiss> {
    let raw = text.0;
    let (radix, rest) =
        if let Some((base, base_radix)) = BASES.iter().find(|(base, _)| raw.starts_with(base)) {
            let Some(tail) = raw.get(base.len()..) else {
                return Err(FactMiss::Syntax);
            };
            (Radix(*base_radix), tail)
        } else if UPPER_BASES.iter().any(|prefix| raw.starts_with(prefix)) {
            return Err(FactMiss::Syntax);
        } else {
            (DECIMAL, raw)
        };
    let suffix_start = rest.char_indices().find(|&(_, ch)| {
        if radix == Radix(16) {
            matches!(ch, 'g'..='z' | 'G'..='Z')
        } else {
            ch.is_ascii_alphabetic()
        }
    });
    match suffix_start {
        Some((idx, _)) => {
            let (digits, suffix) = rest.split_at(idx);
            Ok(LiteralParts {
                digits: LexemeText(digits),
                suffix: LexemeText(suffix),
            })
        }
        None => Ok(LiteralParts {
            digits: LexemeText(rest),
            suffix: LexemeText(EMPTY_TEXT),
        }),
    }
}

/// Split a Rust `FLOAT_NUMBER` lexeme into digits and suffix without heap allocation.
fn split_float_parts(text: LexemeText<'_>) -> LiteralParts<'_> {
    let raw = text.0;
    let mut indices = raw.char_indices();
    if let Some((mut suffix_start, ch)) = indices.by_ref().find(|&(_, ch)| ch.is_ascii_alphabetic())
    {
        if ch == 'e' || ch == 'E' {
            if let Some((next_start, _)) = indices.find(|&(_, next)| next.is_ascii_alphabetic()) {
                suffix_start = next_start;
                let (digits, suffix) = raw.split_at(suffix_start);
                return LiteralParts {
                    digits: LexemeText(digits),
                    suffix: LexemeText(suffix),
                };
            }
            return LiteralParts {
                digits: LexemeText(raw),
                suffix: LexemeText(EMPTY_TEXT),
            };
        }
        let (digits, suffix) = raw.split_at(suffix_start);
        return LiteralParts {
            digits: LexemeText(digits),
            suffix: LexemeText(suffix),
        };
    }
    LiteralParts {
        digits: LexemeText(raw),
        suffix: LexemeText(EMPTY_TEXT),
    }
}

/// Single lexical literal token inside a `LITERAL` green node.
enum LiteralToken<'ast> {
    /// No integer, float, or string literal token found.
    Absent,
    /// Integer literal lexeme.
    Int(LexemeText<'ast>),
    /// Floating-point literal lexeme.
    Float(LexemeText<'ast>),
    /// String literal lexeme.
    String(LexemeText<'ast>),
}

/// Find the single literal token directly inside a `LITERAL` green node.
fn find_literal_token(green: GreenView<'_>) -> LiteralToken<'_> {
    for child in green.0.children() {
        let NodeOrToken::Token(tok) = child else {
            continue;
        };
        let raw_tok = schemas::raw_kind(tok.kind().0);
        if raw_tok == SyntaxKind::INT_NUMBER {
            return LiteralToken::Int(LexemeText(tok.text()));
        }
        if raw_tok == SyntaxKind::FLOAT_NUMBER {
            return LiteralToken::Float(LexemeText(tok.text()));
        }
        if raw_tok == SyntaxKind::STRING {
            return LiteralToken::String(LexemeText(tok.text()));
        }
    }
    LiteralToken::Absent
}

/// Borrow or decode a `StringDecoded`, `NumericDigits`, or `NumericSuffix` literal fact.
pub(in super::super) fn borrowed_literal_fact(
    green: GreenView<'_>,
    property: SyntaxProperty,
) -> BorrowedLiteralFact<'_> {
    if schemas::raw_kind(green.0.kind().0) != SyntaxKind::LITERAL
        || schemas::has_syntax_error(green) == Flag::Raised
    {
        return BorrowedLiteralFact::Absent;
    }
    match find_literal_token(green) {
        LiteralToken::Int(lexeme) => {
            let Ok(parts) = split_int_parts(lexeme) else {
                return BorrowedLiteralFact::Absent;
            };
            if property == SyntaxProperty::NumericDigits {
                BorrowedLiteralFact::Borrowed(parts.digits)
            } else if property == SyntaxProperty::NumericSuffix {
                BorrowedLiteralFact::Borrowed(parts.suffix)
            } else {
                BorrowedLiteralFact::Absent
            }
        }
        LiteralToken::Float(lexeme) => {
            let parts = split_float_parts(lexeme);
            if property == SyntaxProperty::NumericDigits {
                BorrowedLiteralFact::Borrowed(parts.digits)
            } else if property == SyntaxProperty::NumericSuffix {
                BorrowedLiteralFact::Borrowed(parts.suffix)
            } else {
                BorrowedLiteralFact::Absent
            }
        }
        LiteralToken::String(lexeme) if property == SyntaxProperty::StringDecoded => {
            let text = lexeme.0;
            if let Some(after_r) = text.strip_prefix('r') {
                let hashes = after_r.bytes().take_while(|&byte| byte == b'#').count();
                let min_len = hashes.saturating_mul(2).saturating_add(2);
                if after_r.len() >= min_len
                    && after_r.as_bytes().get(hashes) == Some(&b'"')
                    && after_r.as_bytes().get(after_r.len() - hashes - 1) == Some(&b'"')
                    && after_r
                        .as_bytes()
                        .get(after_r.len() - hashes..)
                        .is_some_and(|tail| tail.iter().all(|&byte| byte == b'#'))
                    && let Some(inner) = after_r.get(hashes + 1..after_r.len() - hashes - 1)
                    && !inner.contains('\r')
                {
                    return BorrowedLiteralFact::Borrowed(LexemeText(inner));
                }
            }
            if let Some(inner) = text
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                && !inner.contains('\\')
                && !inner.contains('\r')
            {
                return BorrowedLiteralFact::Borrowed(LexemeText(inner));
            }
            let Ok(SyntaxValue::Text(decoded)) = expression_fact(green, property) else {
                return BorrowedLiteralFact::Absent;
            };
            BorrowedLiteralFact::Owned(OwnedFactText(decoded.into()))
        }
        LiteralToken::Absent | LiteralToken::String(_) => BorrowedLiteralFact::Absent,
    }
}

/// Extract `SyntaxProperty::NumericOrder` as `SyntaxFactBytes` for integer literals (absent for floats).
pub(in super::super) fn numeric_order_bytes(green: GreenView<'_>) -> SyntaxFactBytes<'static> {
    if schemas::has_syntax_error(green) == Flag::Raised {
        return SyntaxFactBytes::Absent;
    }
    let raw = schemas::raw_kind(green.0.kind().0);
    if !Expr::can_cast(raw) {
        return SyntaxFactBytes::Absent;
    }
    let root = SyntaxNode::new_root(green.0.to_owned());
    let Some(expr) = Expr::cast(root) else {
        return SyntaxFactBytes::Absent;
    };
    match numeric_order(expr) {
        Ok(SyntaxValue::Text(key)) => SyntaxFactBytes::Text(key),
        Ok(
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_),
        )
        | Err(_) => SyntaxFactBytes::Absent,
    }
}

/// Extract numeric, range, or string literal properties from an expression or pattern node.
pub(in super::super) fn expression_fact(
    green: GreenView<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if schemas::has_syntax_error(green) == Flag::Raised {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::raw_kind(green.0.kind().0);
    if Pat::can_cast(raw)
        && matches!(
            property,
            SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd | SyntaxProperty::NumericValue
        )
    {
        let root = SyntaxNode::new_root(green.0.to_owned());
        let pat = Pat::cast(root).ok_or(FactMiss::Syntax)?;
        return pat_range_fact(pat, property);
    }
    if !Expr::can_cast(raw) {
        return Err(FactMiss::Inapplicable);
    }
    let root = SyntaxNode::new_root(green.0.to_owned());
    let expr = Expr::cast(root).ok_or(FactMiss::Syntax)?;
    if matches!(
        property,
        SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd | SyntaxProperty::NumericValue
    ) {
        let mut operand = expr;
        while let Expr::ParenExpr(group) = operand {
            operand = group.expr().ok_or(FactMiss::Syntax)?;
        }
        let value = if let Expr::RangeExpr(range) = operand {
            if property == SyntaxProperty::RangeStart {
                signed_integer(range.start().ok_or(FactMiss::Syntax)?)?.0
            } else if property == SyntaxProperty::RangeEnd {
                signed_integer(range.end().ok_or(FactMiss::Syntax)?)?
                    .0
                    .checked_sub(i64::from(
                        range.op_kind().ok_or(FactMiss::Syntax)? == RangeOp::Exclusive,
                    ))
                    .ok_or(FactMiss::Overflow)?
            } else {
                return Err(FactMiss::Inapplicable);
            }
        } else {
            signed_integer(operand)?.0
        };
        return Ok(SyntaxValue::Number(value.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(expr);
    }
    let Expr::Literal(literal) = expr else {
        return Err(FactMiss::Inapplicable);
    };
    let text = literal.syntax().text().to_string();
    literal_fact(LexemeText(&text), property, &literal.kind())
}

/// Parse a literal pattern (possibly parenthesized or negated) into the signed query domain.
fn pat_signed_integer(mut pat: Pat) -> Result<SignedValue, FactMiss> {
    while let Pat::ParenPat(group) = pat {
        pat = group.pat().ok_or(FactMiss::Syntax)?;
    }
    let Pat::LiteralPat(lit_pat) = pat else {
        return Err(FactMiss::Inapplicable);
    };
    let literal = lit_pat.literal().ok_or(FactMiss::Syntax)?;
    let LiteralKind::IntNumber(number) = literal.kind() else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(number.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) {
        return Err(FactMiss::Inapplicable);
    }
    let Ok(val) = number.value() else {
        return Err(FactMiss::Inapplicable);
    };
    let Ok(magnitude) = i128::try_from(val) else {
        return Err(FactMiss::Overflow);
    };
    let signed = if lit_pat.minus_token().is_some() {
        -magnitude
    } else {
        magnitude
    };
    let Ok(narrow) = i64::try_from(signed) else {
        return Err(FactMiss::Overflow);
    };
    Ok(SignedValue(narrow))
}

/// Extract `RangeStart` / `RangeEnd` / `NumericValue` from a Rust pattern.
fn pat_range_fact(mut pat: Pat, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    while let Pat::ParenPat(group) = pat {
        pat = group.pat().ok_or(FactMiss::Syntax)?;
    }
    let value = if let Pat::RangePat(range) = pat {
        if property == SyntaxProperty::RangeStart {
            pat_signed_integer(range.start().ok_or(FactMiss::Syntax)?)?.0
        } else if property == SyntaxProperty::RangeEnd {
            pat_signed_integer(range.end().ok_or(FactMiss::Syntax)?)?
                .0
                .checked_sub(i64::from(
                    range.op_kind().ok_or(FactMiss::Syntax)? == RangeOp::Exclusive,
                ))
                .ok_or(FactMiss::Overflow)?
        } else {
            return Err(FactMiss::Inapplicable);
        }
    } else {
        pat_signed_integer(pat)?.0
    };
    Ok(SyntaxValue::Number(value.into()))
}

/// Extract literal string or numeric sub-properties.
fn literal_fact(
    text: LexemeText<'_>,
    property: SyntaxProperty,
    kind: &LiteralKind,
) -> Result<SyntaxValue, FactMiss> {
    let flag = |value| SyntaxValue::Number(i64::from(value).into());
    let (radix, digits, suffix, form) = match kind {
        LiteralKind::String(string) => {
            if property == SyntaxProperty::StringRaw {
                return Ok(flag(text.0.starts_with('r')));
            }
            if property == SyntaxProperty::StringEscaped {
                return Ok(flag(!text.0.starts_with('r') && text.0.contains('\\')));
            }
            if property != SyntaxProperty::StringDecoded {
                return Err(FactMiss::Inapplicable);
            }
            let Ok(decoded) = string.value() else {
                return Err(FactMiss::Inapplicable);
            };
            return Ok(SyntaxValue::Text(decoded.as_ref().into()));
        }
        LiteralKind::IntNumber(number) => {
            let (prefix, digits, suffix) = number.split_into_parts();
            let radix = if prefix.is_empty() {
                DECIMAL
            } else {
                Radix(
                    BASES
                        .iter()
                        .find(|(base, _)| *base == prefix)
                        .ok_or(FactMiss::Syntax)?
                        .1,
                )
            };
            (
                radix,
                digits,
                suffix,
                if matches!(suffix, F32_SUFFIX | F64_SUFFIX) {
                    NumericForm::Float
                } else {
                    NumericForm::Integer
                },
            )
        }
        LiteralKind::FloatNumber(number) => {
            let (digits, suffix) = number.split_into_parts();
            (DECIMAL, digits, suffix, NumericForm::Float)
        }
        LiteralKind::ByteString(_)
        | LiteralKind::CString(_)
        | LiteralKind::Char(_)
        | LiteralKind::Byte(_)
        | LiteralKind::Bool(_) => return Err(FactMiss::Inapplicable),
    };
    number_parts(
        radix,
        LexemeText(digits),
        LexemeText(suffix),
        form,
        property,
    )
}

/// Extract digits, radix, float form, and suffix facts for a numeric literal.
fn number_parts(
    radix: Radix,
    digits: LexemeText<'_>,
    suffix: LexemeText<'_>,
    form: NumericForm,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    Ok(if property == SyntaxProperty::NumericDigits {
        SyntaxValue::Text(digits.0.into())
    } else if property == SyntaxProperty::NumericSuffix {
        SyntaxValue::Text(suffix.0.into())
    } else if property == SyntaxProperty::NumericRadix {
        SyntaxValue::Number(i64::from(radix.0).into())
    } else if property == SyntaxProperty::NumericFloat {
        SyntaxValue::Number(i64::from(form == NumericForm::Float).into())
    } else {
        return Err(FactMiss::Inapplicable);
    })
}

/// Format one float ordering key for an explicit or inferred precision suffix.
fn format_float_order(
    text: LexemeText<'_>,
    sign: Signedness,
    suffix: NumericSuffix<'_>,
) -> Result<OrderKey, FactMiss> {
    let parsed = match suffix {
        NumericSuffix::Present(name) if <&str>::from(name) == F32_SUFFIX => {
            text.0.parse::<f32>().map(f64::from)
        }
        NumericSuffix::Absent => text.0.parse::<f64>(),
        NumericSuffix::Present(name) if <&str>::from(name) == F64_SUFFIX => text.0.parse::<f64>(),
        NumericSuffix::Present(_) => return Err(FactMiss::Inapplicable),
    };
    let Ok(value) = parsed else {
        return Err(FactMiss::Inapplicable);
    };
    let signed = if sign == Signedness::Negative {
        -value
    } else {
        value
    };
    match SyntaxValue::from(FloatOrderValue(signed)) {
        SyntaxValue::Text(key) => Ok(OrderKey(key.into())),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => Err(FactMiss::Inapplicable),
    }
}

/// Compute lexical ordering key for signed integer or float expressions.
fn numeric_order(mut expr: Expr) -> Result<SyntaxValue, FactMiss> {
    let mut sign = Signedness::Positive;
    let literal = loop {
        if let Expr::ParenExpr(group) = expr {
            expr = group.expr().ok_or(FactMiss::Syntax)?;
        } else if let Expr::PrefixExpr(prefix) = expr {
            if prefix.op_kind() != Some(UnaryOp::Neg) {
                return Err(FactMiss::Inapplicable);
            }
            sign = match sign {
                Signedness::Positive => Signedness::Negative,
                Signedness::Negative => Signedness::Positive,
            };
            expr = prefix.expr().ok_or(FactMiss::Syntax)?;
        } else if let Expr::Literal(lit) = expr {
            break lit;
        } else {
            return Err(FactMiss::Inapplicable);
        }
    };
    match literal.kind() {
        LiteralKind::IntNumber(n) if matches!(n.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) => {
            let suffix = n.suffix().map_or(NumericSuffix::Absent, |text| {
                NumericSuffix::Present(text.into())
            });
            let value_str = n.value_string();
            let key = format_float_order(LexemeText(&value_str), sign, suffix)?.0;
            let precision = match suffix {
                NumericSuffix::Absent => FloatPrecision::Inferred(
                    format_float_order(
                        LexemeText(&value_str),
                        sign,
                        NumericSuffix::Present(NameText::from(F32_SUFFIX)),
                    )?
                    .0,
                ),
                NumericSuffix::Present(name) if <&str>::from(name) == F32_SUFFIX => {
                    FloatPrecision::Single
                }
                NumericSuffix::Present(name) if <&str>::from(name) == F64_SUFFIX => {
                    FloatPrecision::Double
                }
                NumericSuffix::Present(_) => return Err(FactMiss::Inapplicable),
            };
            Ok(SyntaxValue::FloatOrder { key, precision })
        }
        LiteralKind::FloatNumber(n) => {
            let suffix = n.suffix().map_or(NumericSuffix::Absent, |text| {
                NumericSuffix::Present(text.into())
            });
            let value_str = n.value_string();
            let key = format_float_order(LexemeText(&value_str), sign, suffix)?.0;
            let precision = match suffix {
                NumericSuffix::Absent => FloatPrecision::Inferred(
                    format_float_order(
                        LexemeText(&value_str),
                        sign,
                        NumericSuffix::Present(NameText::from(F32_SUFFIX)),
                    )?
                    .0,
                ),
                NumericSuffix::Present(name) if <&str>::from(name) == F32_SUFFIX => {
                    FloatPrecision::Single
                }
                NumericSuffix::Present(name) if <&str>::from(name) == F64_SUFFIX => {
                    FloatPrecision::Double
                }
                NumericSuffix::Present(_) => return Err(FactMiss::Inapplicable),
            };
            Ok(SyntaxValue::FloatOrder { key, precision })
        }
        LiteralKind::IntNumber(n) => {
            let Ok(value) = n.value() else {
                return Err(FactMiss::Inapplicable);
            };
            let negative = if sign == Signedness::Negative {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            Ok(SyntaxValue::from(IntOrderInput {
                sign: if negative == Flag::Raised {
                    OrderSign::Negative
                } else {
                    OrderSign::NonNegative
                },
                magnitude: value,
            }))
        }
        LiteralKind::Bool(_)
        | LiteralKind::Byte(_)
        | LiteralKind::Char(_)
        | LiteralKind::ByteString(_)
        | LiteralKind::CString(_)
        | LiteralKind::String(_) => Err(FactMiss::Inapplicable),
    }
}

/// Parse an integer expression (optionally negated) into the signed query domain.
fn signed_integer(expr: Expr) -> Result<SignedValue, FactMiss> {
    let (literal, sign) = if let Expr::PrefixExpr(prefix) = expr {
        if prefix.op_kind().ok_or(FactMiss::Syntax)? != UnaryOp::Neg {
            return Err(FactMiss::Inapplicable);
        }
        (prefix.expr().ok_or(FactMiss::Syntax)?, Signedness::Negative)
    } else {
        (expr, Signedness::Positive)
    };
    let Expr::Literal(value) = literal else {
        return Err(FactMiss::Inapplicable);
    };
    signed_literal(&value, sign)
}

/// Parse one integer literal with explicit sign into the signed query domain.
fn signed_literal(value: &Literal, sign: Signedness) -> Result<SignedValue, FactMiss> {
    let LiteralKind::IntNumber(number) = value.kind() else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(number.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) {
        return Err(FactMiss::Inapplicable);
    }
    let Ok(val) = number.value() else {
        return Err(FactMiss::Inapplicable);
    };
    let Ok(magnitude) = i128::try_from(val) else {
        return Err(FactMiss::Overflow);
    };
    let signed = match sign {
        Signedness::Positive => magnitude,
        Signedness::Negative => -magnitude,
    };
    let Ok(narrow) = i64::try_from(signed) else {
        return Err(FactMiss::Overflow);
    };
    Ok(SignedValue(narrow))
}
