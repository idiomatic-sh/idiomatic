//! Pure node-local JSON literal, static-name, numeric, and expression-key facts over flat nodes.

use super::super::constants::{JSON_DECIMAL_RADIX, SCRATCH_RETAIN_BYTES};
use super::super::schemas;
use super::super::types::{FactMiss, JsonNode, JsonNumberForm, SourceText};
use super::canonical;
use core::cell::RefCell;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::{
    SyntaxValue, encode_float_order, encode_i128_order,
};
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonEscapeState, JsonField, JsonNodeKind};

/// Immutable capability contract for the JSON/JSONC adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::RangeEnd)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem)
        .without(SyntaxProperty::BindingId)
        .without(SyntaxProperty::BindingKind)
        .without(SyntaxProperty::BindingState)
        .without(SyntaxProperty::BindingAccess)
        .without(SyntaxProperty::BindingReads)
        .without(SyntaxProperty::BindingWrites)
        .without(SyntaxProperty::BindingDepth)
        .without(SyntaxProperty::BindingValueReads)
        .without(SyntaxProperty::BindingDeclaration)
        .without(SyntaxProperty::BindingTarget)
        .without(SyntaxProperty::ConstantKey)
        .without(SyntaxProperty::ScopeId)
        .without(SyntaxProperty::FlowReachable)
        .without(SyntaxProperty::FlowImplicitReturn)
        .without(SyntaxProperty::FlowPath)
        .without(SyntaxProperty::PatternStatus)
        .without(SyntaxProperty::PatternFlags)
        .without(SyntaxProperty::PatternCharacter)
        .without(SyntaxProperty::PatternClass)
        .without(SyntaxProperty::PatternSequence)
        .without(SyntaxProperty::PatternIssue)
        .without(SyntaxProperty::PatternReference);
    ProviderCapabilities {
        supported_properties,
        token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::UnicodeEscapeOnly,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Borrowed raw slice covering `flat`'s byte range in `source`.
#[inline]
pub(super) fn raw_slice(flat: FlatNode<JsonNodeKind, JsonField>, source: SourceText<'_>) -> &str {
    let start = schemas::u32_to_usize(u32::from(flat.start()));
    let end = schemas::u32_to_usize(u32::from(flat.end()));
    let mut text = "";
    if let Some(sub) = source.0.get(start..end) {
        text = sub;
    }
    text
}

/// Borrowed raw content between quotes for a string literal node.
#[inline]
pub(super) fn string_inner_slice(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'_>,
) -> &str {
    let start = schemas::u32_to_usize(u32::from(flat.start())).saturating_add(1_usize);
    let end = schemas::u32_to_usize(u32::from(flat.end())).saturating_sub(1_usize);
    let mut text = "";
    if let Some(sub) = source.0.get(start..end) {
        text = sub;
    }
    text
}

/// Parse 4 ASCII hex digits starting at `pos` inside a validated JSON string body.
fn decode_hex4(bytes: &[u8], pos: usize) -> u32 {
    let Some(slice) = bytes.get(pos..pos.saturating_add(4_usize)) else {
        return 0_u32;
    };
    let mut acc = 0_u32;
    for &digit in slice {
        let nibble = match digit {
            b'0'..=b'9' => u32::from(digit - b'0'),
            b'a'..=b'f' => u32::from(digit - b'a').saturating_add(10_u32),
            b'A'..=b'F' => u32::from(digit - b'A').saturating_add(10_u32),
            _ => 0_u32,
        };
        acc = (acc << 4_u32) | nibble;
    }
    acc
}

/// Decoded character and next byte index produced by one JSON backslash escape sequence.
enum DecodedEscape {
    /// Emitted scalar value and the byte offset immediately after the escape.
    Char(char, usize),
    /// Malformed or truncated escape advancing directly to `next_pos`.
    Skip(usize),
}

/// Decode one validated escape sequence at `bytes[esc_pos] == b'\\'`.
fn decode_one_escape(bytes: &[u8], esc_pos: usize) -> DecodedEscape {
    let Some(&kind) = bytes.get(esc_pos.saturating_add(1_usize)) else {
        return DecodedEscape::Skip(bytes.len());
    };
    match kind {
        b'"' => DecodedEscape::Char('"', esc_pos.saturating_add(2_usize)),
        b'\\' => DecodedEscape::Char('\\', esc_pos.saturating_add(2_usize)),
        b'/' => DecodedEscape::Char('/', esc_pos.saturating_add(2_usize)),
        b'b' => DecodedEscape::Char('\u{08}', esc_pos.saturating_add(2_usize)),
        b'f' => DecodedEscape::Char('\u{0C}', esc_pos.saturating_add(2_usize)),
        b'n' => DecodedEscape::Char('\n', esc_pos.saturating_add(2_usize)),
        b'r' => DecodedEscape::Char('\r', esc_pos.saturating_add(2_usize)),
        b't' => DecodedEscape::Char('\t', esc_pos.saturating_add(2_usize)),
        b'u' => {
            let hex_pos = esc_pos.saturating_add(2_usize);
            let code = decode_hex4(bytes, hex_pos);
            let after_first = hex_pos.saturating_add(4_usize);
            if (0xD800_u32..=0xDBFF_u32).contains(&code) {
                let low_hex = after_first.saturating_add(2_usize);
                let low = decode_hex4(bytes, low_hex);
                let combined = 0x10000_u32
                    .saturating_add((code.saturating_sub(0xD800_u32)) << 10_u32)
                    .saturating_add(low.saturating_sub(0xDC00_u32));
                let next_pos = low_hex.saturating_add(4_usize);
                return match char::from_u32(combined) {
                    Some(ch) => DecodedEscape::Char(ch, next_pos),
                    None => DecodedEscape::Skip(next_pos),
                };
            }
            match char::from_u32(code) {
                Some(ch) => DecodedEscape::Char(ch, after_first),
                None => DecodedEscape::Skip(after_first),
            }
        }
        _ => DecodedEscape::Skip(esc_pos.saturating_add(2_usize)),
    }
}

/// Decode a validated escaped JSON string inner slice (without quotes) into `out`.
pub(super) fn decode_json_string_into(inner: &str, out: &mut String) {
    let bytes = inner.as_bytes();
    out.reserve(bytes.len());
    let mut chunk_start = 0_usize;
    let mut skip_until = 0_usize;
    for (idx, &byte) in bytes.iter().enumerate() {
        if idx < skip_until || byte != b'\\' {
            continue;
        }
        if let Some(prefix) = inner.get(chunk_start..idx) {
            out.push_str(prefix);
        }
        let next_pos = match decode_one_escape(bytes, idx) {
            DecodedEscape::Char(ch, next) => {
                out.push(ch);
                next
            }
            DecodedEscape::Skip(next) => next,
        };
        chunk_start = next_pos;
        skip_until = next_pos;
    }
    if let Some(tail) = inner.get(chunk_start..) {
        out.push_str(tail);
    }
}

/// Borrowed or freshly decoded UTF-8 string value for a JSON string node.
enum DecodedString<'a> {
    /// Unescaped string slice borrowed directly from source text.
    Borrowed(&'a str),
    /// Decoded string allocated only when backslash escapes are present.
    Owned(String),
}

impl DecodedString<'_> {
    /// Convert into `SyntaxValue::Text`.
    #[inline]
    fn into_syntax_value(self) -> SyntaxValue {
        match self {
            Self::Borrowed(text) => SyntaxValue::Text(text.into()),
            Self::Owned(text) => SyntaxValue::Text(text.into()),
        }
    }
}

/// Decode a string node with zero allocation when unescaped.
#[inline]
fn decode_string_node(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'_>,
) -> DecodedString<'_> {
    let inner = string_inner_slice(flat, source);
    match flat.kind().escape_state() {
        JsonEscapeState::Plain => DecodedString::Borrowed(inner),
        JsonEscapeState::Escaped => {
            let mut out = String::with_capacity(inner.len());
            decode_json_string_into(inner, &mut out);
            DecodedString::Owned(out)
        }
    }
}

/// Inspect a string node's decoded UTF-8 bytes without holding a `RefCell` borrow across `inspect`.
#[inline]
fn inspect_string_bytes<R>(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let inner = string_inner_slice(flat, source);
    match flat.kind().escape_state() {
        JsonEscapeState::Plain => FactBytesMatch::Found(inspect(inner.as_bytes())),
        JsonEscapeState::Escaped => {
            let mut buf = {
                let mut slot = scratch.borrow_mut();
                core::mem::take(&mut *slot)
            };
            buf.clear();
            decode_json_string_into(inner, &mut buf);
            let result = inspect(buf.as_bytes());
            if buf.capacity() > SCRATCH_RETAIN_BYTES {
                buf.clear();
                buf.shrink_to(SCRATCH_RETAIN_BYTES);
            }
            let mut slot = scratch.borrow_mut();
            if buf.capacity() >= slot.capacity() {
                *slot = buf;
            }
            FactBytesMatch::Found(result)
        }
    }
}

/// Zero-alloc `with_fact_bytes` fast path for `StaticName`.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    match flat.kind() {
        JsonNodeKind::Member => {
            let key_idx = schemas::u32_to_usize(node.0.saturating_add(1_u32));
            let Some(&key_flat) = nodes.get(key_idx) else {
                return FactBytesMatch::Absent;
            };
            inspect_string_bytes(key_flat, source, scratch, inspect)
        }
        JsonNodeKind::String | JsonNodeKind::EscapedString => {
            inspect_string_bytes(flat, source, scratch, inspect)
        }
        JsonNodeKind::Number => FactBytesMatch::Found(inspect(raw_slice(flat, source).as_bytes())),
        JsonNodeKind::Boolean => {
            let literal: &[u8] = if raw_slice(flat, source).starts_with('t') {
                b"true"
            } else {
                b"false"
            };
            FactBytesMatch::Found(inspect(literal))
        }
        JsonNodeKind::Null => FactBytesMatch::Found(inspect(b"null")),
        JsonNodeKind::JsonText | JsonNodeKind::Object | JsonNodeKind::Array => {
            FactBytesMatch::Absent
        }
    }
}

/// Zero-alloc `with_fact_bytes` fast path for `StringDecoded`.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    if matches!(
        flat.kind(),
        JsonNodeKind::String | JsonNodeKind::EscapedString
    ) {
        inspect_string_bytes(flat, source, scratch, inspect)
    } else {
        FactBytesMatch::Absent
    }
}

/// Zero-alloc `with_fact_bytes` fast path for `NumericDigits`.
#[inline]
pub(in super::super) fn with_numeric_digits_bytes<R>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    if flat.kind() != JsonNodeKind::Number {
        return FactBytesMatch::Absent;
    }
    FactBytesMatch::Found(inspect(raw_slice(flat, source).as_bytes()))
}

/// Resolve node-local JSON syntax facts directly from a flat `JsonNode`.
pub(in super::super) fn node_local_fact(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(nodes, node, source),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(nodes, node, source, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(nodes, node, source, property),
        SyntaxProperty::ExpressionKey => canonical::expression_key(nodes, node, source),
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
        | SyntaxProperty::ConstantKey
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
fn static_name(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    match flat.kind() {
        JsonNodeKind::Member => {
            let key_idx = schemas::u32_to_usize(node.0.saturating_add(1_u32));
            let Some(&key_flat) = nodes.get(key_idx) else {
                return Err(FactMiss::Inapplicable);
            };
            Ok(decode_string_node(key_flat, source).into_syntax_value())
        }
        JsonNodeKind::String | JsonNodeKind::EscapedString => {
            Ok(decode_string_node(flat, source).into_syntax_value())
        }
        JsonNodeKind::Number => Ok(SyntaxValue::Text(raw_slice(flat, source).into())),
        JsonNodeKind::Boolean => {
            let slice = raw_slice(flat, source);
            let literal = if slice.starts_with('t') {
                "true"
            } else {
                "false"
            };
            Ok(SyntaxValue::Text(literal.into()))
        }
        JsonNodeKind::Null => Ok(SyntaxValue::Text("null".into())),
        JsonNodeKind::JsonText | JsonNodeKind::Object | JsonNodeKind::Array => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// Decoded, raw, or escaped facts for JSON string literals and member keys.
fn string_fact(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(
        flat.kind(),
        JsonNodeKind::String | JsonNodeKind::EscapedString
    ) {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringDecoded {
        return Ok(decode_string_node(flat, source).into_syntax_value());
    }
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let is_escaped = matches!(flat.kind().escape_state(), JsonEscapeState::Escaped);
        return Ok(SyntaxValue::Number(i64::from(is_escaped).into()));
    }
    Err(FactMiss::Inapplicable)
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
fn numeric_fact(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    if flat.kind() != JsonNodeKind::Number {
        return Err(FactMiss::Inapplicable);
    }
    let raw = raw_slice(flat, source);
    let form = classify_number(raw);
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(JSON_DECIMAL_RADIX.into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericFloat {
        let is_float = matches!(form, JsonNumberForm::Float);
        return Ok(SyntaxValue::Number(i64::from(is_float).into()));
    }
    if property == SyntaxProperty::NumericValue {
        if form != JsonNumberForm::Integer {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = raw.parse::<i64>().map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        })?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(raw, form);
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
            Ok(encode_i128_order(signed))
        }
        JsonNumberForm::Float => {
            let parsed = raw.parse::<f64>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Inapplicable
            })?;
            Ok(encode_float_order(parsed))
        }
    }
}
