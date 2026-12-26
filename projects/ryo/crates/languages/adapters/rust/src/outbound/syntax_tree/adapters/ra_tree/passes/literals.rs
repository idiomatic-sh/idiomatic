//! Numeric literal, range, and string literal fact extraction for `ra_tree`.

use super::super::constants::{BASES, DECIMAL, F32_SUFFIX, F64_SUFFIX, INTEGER_SUFFIXES};
use super::super::schemas;
use super::super::types::{
    DecimalEnd, DecodedNumber, DigitsEnd, FactMiss, GreenView, IntegerValue, Notation, NumberValue,
    NumericForm, NumericSuffix, OrderDomain, OrderKey, Radix, SignedValue, Signedness,
};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::ast::{Expr, Literal, LiteralKind, Pat, RangeItem as _, RangeOp, UnaryOp};
use ra_ap_syntax::{AstNode as _, Edition, SyntaxNode};
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::walk::concepts::syntax_stream::schema::{FloatPrecision, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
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
        text.parse::<f32>()
            .map(|value| FloatBits::from(f64::from(value).to_bits()))
            .map_err(|_error| FactMiss::Syntax)
    } else if suffix.0.is_empty() || suffix.0 == F64_SUFFIX {
        text.parse::<f64>()
            .map(|value| FloatBits::from(value.to_bits()))
            .map_err(|_error| FactMiss::Syntax)
    } else {
        Err(FactMiss::Syntax)
    }
}

/// Find where the decimal mantissa and optional exponent end.
fn decimal_end(text: LexemeText<'_>) -> DecimalEnd {
    let bytes = text.0.as_bytes();
    let digits_from = |from| {
        from + bytes
            .get(from..)
            .unwrap_or_default()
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

/// Extract a lexical fact for a direct literal token (`INT_NUMBER`, `FLOAT_NUMBER`, `STRING`).
pub(in super::super) fn token_fact(
    source: LexemeText<'_>,
    token: SyntaxToken,
    property: SyntaxProperty,
) -> SyntaxValue {
    let start = usize::try_from(u32::from(token.span.start)).unwrap_or(usize::MAX);
    let end = usize::try_from(u32::from(token.span.end)).unwrap_or(usize::MAX);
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

/// Extract `RangeStart` / `RangeEnd` / `NumericValue` from a Rust pattern.
fn pat_range_fact(mut pat: Pat, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    while let Pat::ParenPat(group) = pat {
        pat = group.pat().ok_or(FactMiss::Syntax)?;
    }
    let value = if let Pat::RangePat(range) = pat {
        if property == SyntaxProperty::RangeStart {
            let start = range.start().ok_or(FactMiss::Syntax)?;
            let SyntaxValue::Number(num) = pat_range_fact(start, SyntaxProperty::NumericValue)?
            else {
                return Err(FactMiss::Inapplicable);
            };
            i64::from(num)
        } else if property == SyntaxProperty::RangeEnd {
            let end = range.end().ok_or(FactMiss::Syntax)?;
            let SyntaxValue::Number(num) = pat_range_fact(end, SyntaxProperty::NumericValue)?
            else {
                return Err(FactMiss::Inapplicable);
            };
            i64::from(num)
                .checked_sub(i64::from(
                    range.op_kind().ok_or(FactMiss::Syntax)? == RangeOp::Exclusive,
                ))
                .ok_or(FactMiss::Overflow)?
        } else {
            return Err(FactMiss::Inapplicable);
        }
    } else if let Pat::LiteralPat(lit_pat) = pat {
        let literal = lit_pat.literal().ok_or(FactMiss::Syntax)?;
        let sign = if lit_pat.minus_token().is_some() {
            Signedness::Negative
        } else {
            Signedness::Positive
        };
        signed_literal(&literal, sign)?.0
    } else {
        return Err(FactMiss::Inapplicable);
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
            let decoded = string.value().map_err(|_error| FactMiss::Inapplicable)?;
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

/// Format one domain-tagged 128-bit magnitude ordering key.
fn format_order_key(domain: OrderDomain, sign: Signedness, magnitude: IntegerValue) -> OrderKey {
    let prefix = match domain {
        OrderDomain::Integer => 'i',
        OrderDomain::Float => 'f',
    };
    let (tag, bits) = if sign == Signedness::Negative && magnitude.0 > 0 {
        ('0', !magnitude.0)
    } else {
        ('1', magnitude.0)
    };
    OrderKey(format!("{prefix}{tag}{bits:032x}"))
}

/// Format one float ordering key for an explicit or inferred precision suffix.
fn format_float_order(
    text: LexemeText<'_>,
    sign: Signedness,
    suffix: NumericSuffix<'_>,
) -> Result<OrderKey, FactMiss> {
    let value = match suffix {
        NumericSuffix::Present(name) if <&str>::from(name) == F32_SUFFIX => {
            text.0.parse::<f32>().map(f64::from)
        }
        NumericSuffix::Absent => text.0.parse::<f64>(),
        NumericSuffix::Present(name) if <&str>::from(name) == F64_SUFFIX => text.0.parse::<f64>(),
        NumericSuffix::Present(_) => return Err(FactMiss::Inapplicable),
    }
    .map_err(|_error| FactMiss::Inapplicable)?;
    Ok(format_order_key(
        OrderDomain::Float,
        sign,
        IntegerValue(u128::from(value.to_bits())),
    ))
}

/// Build a `SyntaxValue::FloatOrder` for a float literal text and suffix.
fn float_order_value(
    text: LexemeText<'_>,
    sign: Signedness,
    suffix: NumericSuffix<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let key = format_float_order(text, sign, suffix)?.0;
    let precision = match suffix {
        NumericSuffix::Absent => FloatPrecision::Inferred(
            format_float_order(text, sign, NumericSuffix::Present(NameText::from(F32_SUFFIX)))?.0,
        ),
        NumericSuffix::Present(name) if <&str>::from(name) == F32_SUFFIX => FloatPrecision::Single,
        NumericSuffix::Present(name) if <&str>::from(name) == F64_SUFFIX => FloatPrecision::Double,
        NumericSuffix::Present(_) => return Err(FactMiss::Inapplicable),
    };
    Ok(SyntaxValue::FloatOrder { key, precision })
}

/// Compute lexical ordering key for signed integer or float expressions.
fn numeric_order(mut expr: Expr) -> Result<SyntaxValue, FactMiss> {
    let mut sign = Signedness::Positive;
    loop {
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
        } else if let Expr::Literal(literal) = expr {
            return match literal.kind() {
                LiteralKind::IntNumber(n)
                    if matches!(n.suffix(), Some(F32_SUFFIX | F64_SUFFIX)) =>
                {
                    let suffix = n.suffix().map_or(NumericSuffix::Absent, |text| {
                        NumericSuffix::Present(text.into())
                    });
                    float_order_value(LexemeText(&n.value_string()), sign, suffix)
                }
                LiteralKind::FloatNumber(n) => {
                    let suffix = n.suffix().map_or(NumericSuffix::Absent, |text| {
                        NumericSuffix::Present(text.into())
                    });
                    float_order_value(LexemeText(&n.value_string()), sign, suffix)
                }
                LiteralKind::IntNumber(n) => {
                    let value = n.value().map_err(|_error| FactMiss::Inapplicable)?;
                    let key = format_order_key(OrderDomain::Integer, sign, IntegerValue(value));
                    Ok(SyntaxValue::Text(key.0.into()))
                }
                LiteralKind::Bool(_)
                | LiteralKind::Byte(_)
                | LiteralKind::Char(_)
                | LiteralKind::ByteString(_)
                | LiteralKind::CString(_)
                | LiteralKind::String(_) => Err(FactMiss::Inapplicable),
            };
        } else {
            return Err(FactMiss::Inapplicable);
        }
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
    let magnitude = number
        .value()
        .map_err(|_error| FactMiss::Inapplicable)
        .and_then(|val| i128::try_from(val).map_err(|_error| FactMiss::Overflow))?;
    let signed = match sign {
        Signedness::Positive => magnitude,
        Signedness::Negative => -magnitude,
    };
    i64::try_from(signed)
        .map(SignedValue)
        .map_err(|_error| FactMiss::Overflow)
}
