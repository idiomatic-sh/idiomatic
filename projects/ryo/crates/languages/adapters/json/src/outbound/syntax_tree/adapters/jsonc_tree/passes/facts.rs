//! Pure node-local JSON literal, static-name, numeric, and expression-key facts.

use super::super::constants::JSON_DECIMAL_RADIX;
use super::super::types::{FactMiss, JsonInner, JsonNode, JsonNumberForm, SourceText};
use core::fmt::Write as _;
use jsonc_parser::ast::{ObjectPropName, Value};
use jsonc_parser::common::{Range, Ranged as _};
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};

/// Resolve node-local JSON syntax facts directly from a `JsonNode`.
pub(in super::super) fn node_local_fact(
    node: JsonNode<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(node),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(node, source, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(node, property),
        SyntaxProperty::ExpressionKey => expression_key(node),
        SyntaxProperty::ExpressionPure => Ok(SyntaxValue::Number(1_i64.into())),
        SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => Err(FactMiss::Inapplicable),
    }
}

/// Static spelling of a JSON member key or scalar literal.
fn static_name(node: JsonNode<'_>) -> Result<SyntaxValue, FactMiss> {
    match node.inner {
        JsonInner::Member(prop) => Ok(SyntaxValue::Text(prop.name.as_str().into())),
        JsonInner::PropName(name) => Ok(SyntaxValue::Text(name.as_str().into())),
        JsonInner::Value(Value::StringLit(lit)) => Ok(SyntaxValue::Text(lit.value.as_ref().into())),
        JsonInner::Value(Value::BooleanLit(lit)) => {
            let word = if lit.value { "true" } else { "false" };
            Ok(SyntaxValue::Text(word.into()))
        }
        JsonInner::Value(Value::NullKeyword(_)) => Ok(SyntaxValue::Text("null".into())),
        JsonInner::Value(Value::NumberLit(lit)) => Ok(SyntaxValue::Text(lit.value.into())),
        JsonInner::Root | JsonInner::Value(Value::Object(_) | Value::Array(_)) => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// Decoded, raw, or escaped facts for JSON string literals and member keys.
fn string_fact(
    node: JsonNode<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (decoded, range) = match node.inner {
        JsonInner::Value(Value::StringLit(lit)) | JsonInner::PropName(ObjectPropName::String(lit)) => {
            (lit.value.as_ref(), lit.range)
        }
        JsonInner::PropName(ObjectPropName::Word(lit)) => (lit.value, lit.range),
        JsonInner::Root
        | JsonInner::Member(_)
        | JsonInner::Value(
            Value::Object(_)
            | Value::Array(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_),
        ) => return Err(FactMiss::Inapplicable),
    };
    if property == SyntaxProperty::StringDecoded {
        return Ok(SyntaxValue::Text(decoded.into()));
    }
    if property == SyntaxProperty::StringRaw {
        // JSON has only double-quoted interpreted strings (no raw string syntax).
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let raw = raw_slice(range, source);
        return Ok(SyntaxValue::Number(i64::from(raw.contains('\\')).into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Extract the raw source slice for `range`.
#[inline]
fn raw_slice(range: Range, source: SourceText<'_>) -> &str {
    source.0.get(range.start..range.end).unwrap_or_default()
}

/// Classify a JSON number literal as exact integer or floating-point.
fn classify_number(raw: &str) -> JsonNumberForm {
    if raw.contains(['.', 'e', 'E']) {
        JsonNumberForm::Float
    } else {
        JsonNumberForm::Integer
    }
}

/// Numeric literal facts for JSON numbers.
fn numeric_fact(node: JsonNode<'_>, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    let JsonInner::Value(Value::NumberLit(lit)) = node.inner else {
        return Err(FactMiss::Inapplicable);
    };
    let form = classify_number(lit.value);
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(JSON_DECIMAL_RADIX.into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(lit.value.into()));
    }
    if property == SyntaxProperty::NumericFloat {
        let is_float = matches!(form, JsonNumberForm::Float);
        return Ok(SyntaxValue::Number(i64::from(is_float).into()));
    }
    if property == SyntaxProperty::NumericValue {
        if form != JsonNumberForm::Integer {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = lit.value.parse::<i64>().map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        })?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(lit.value, form);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for a JSON number literal.
fn numeric_order_key(raw: &str, form: JsonNumberForm) -> Result<SyntaxValue, FactMiss> {
    match form {
        JsonNumberForm::Integer => {
            let signed = raw.parse::<i128>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Overflow
            })?;
            let magnitude = signed.unsigned_abs();
            let (tag, bits) = if signed < 0_i128 {
                ('0', !magnitude)
            } else {
                ('1', magnitude)
            };
            let mut key = String::with_capacity(34_usize);
            if write!(key, "i{tag}{bits:032x}").is_err() {
                return Err(FactMiss::Overflow);
            }
            Ok(SyntaxValue::Text(key.into()))
        }
        JsonNumberForm::Float => {
            let parsed = raw.parse::<f64>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Inapplicable
            })?;
            if parsed.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            let bits = parsed.to_bits();
            let ordered = if (bits & (1_u64 << 63_u32)) != 0_u64 {
                !bits
            } else {
                bits ^ (1_u64 << 63_u32)
            };
            let mut key = String::with_capacity(17_usize);
            if write!(key, "f{ordered:016x}").is_err() {
                return Err(FactMiss::Overflow);
            }
            Ok(SyntaxValue::Text(key.into()))
        }
    }
}

/// Position-independent canonical JSON structural key for `ExpressionKey` comparison.
fn expression_key(node: JsonNode<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut buf = String::new();
    match node.inner {
        JsonInner::Value(value) => write_canonical_value(value, &mut buf),
        JsonInner::Member(prop) => {
            write_canonical_string(prop.name.as_str(), &mut buf);
            buf.push(':');
            write_canonical_value(&prop.value, &mut buf);
        }
        JsonInner::PropName(name) => write_canonical_string(name.as_str(), &mut buf),
        JsonInner::Root => return Err(FactMiss::Inapplicable),
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: buf.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Serialize `value` into a deterministic, whitespace-free canonical JSON representation.
fn write_canonical_value(value: &Value<'_>, out: &mut String) {
    match value {
        Value::StringLit(lit) => write_canonical_string(lit.value.as_ref(), out),
        Value::NumberLit(lit) => {
            out.push('n');
            out.push(':');
            out.push_str(lit.value);
        }
        Value::BooleanLit(lit) => {
            out.push_str(if lit.value { "b:true" } else { "b:false" });
        }
        Value::NullKeyword(_) => out.push_str("null"),
        Value::Array(arr) => {
            out.push('[');
            for (idx, elem) in arr.elements.iter().enumerate() {
                if idx > 0_usize {
                    out.push(',');
                }
                write_canonical_value(elem, out);
            }
            out.push(']');
        }
        Value::Object(obj) => {
            out.push('{');
            let mut sorted: Vec<_> = obj.properties.iter().collect();
            sorted.sort_by(|lhs, rhs| {
                lhs.name
                    .as_str()
                    .cmp(rhs.name.as_str())
                    .then_with(|| lhs.range().start.cmp(&rhs.range().start))
            });
            for (idx, prop) in sorted.into_iter().enumerate() {
                if idx > 0_usize {
                    out.push(',');
                }
                write_canonical_string(prop.name.as_str(), out);
                out.push(':');
                write_canonical_value(&prop.value, out);
            }
            out.push('}');
        }
    }
}

/// Append a quoted, escaped string into `out` so canonical keys never collide across types.
fn write_canonical_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
}
