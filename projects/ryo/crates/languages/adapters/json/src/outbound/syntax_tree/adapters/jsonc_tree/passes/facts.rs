//! Pure node-local JSON literal, static-name, numeric, and expression-key facts over flat nodes.

use super::super::constants::{JSON_DECIMAL_RADIX, SCRATCH_RETAIN_BYTES};
use super::super::schemas;
use super::super::types::{
    EscapePresence, FactMiss, FlatJsonNode, FlatKind, JsonNode, JsonNumberForm, SourceText,
};
use core::cell::RefCell;
use core::fmt::Write as _;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};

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
    }
}

/// Borrowed raw slice covering `flat`'s byte range in `source`.
#[inline]
pub(super) fn raw_slice(flat: FlatJsonNode, source: SourceText<'_>) -> &str {
    let start = schemas::u32_to_usize(flat.start);
    let end = schemas::u32_to_usize(flat.end);
    source.0.get(start..end).unwrap_or_default()
}

/// Borrowed raw content between quotes for a `FlatKind::String` node.
#[inline]
pub(super) fn string_inner_slice(flat: FlatJsonNode, source: SourceText<'_>) -> &str {
    let start = schemas::u32_to_usize(flat.start).saturating_add(1_usize);
    let end = schemas::u32_to_usize(flat.end).saturating_sub(1_usize);
    source.0.get(start..end).unwrap_or_default()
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

/// Decode one validated escape sequence at `bytes[esc_pos] == b'\\'`, appending to `out`.
fn decode_one_escape(bytes: &[u8], esc_pos: usize, out: &mut String) -> usize {
    let Some(&kind) = bytes.get(esc_pos.saturating_add(1_usize)) else {
        return bytes.len();
    };
    match kind {
        b'"' => {
            out.push('"');
            esc_pos.saturating_add(2_usize)
        }
        b'\\' => {
            out.push('\\');
            esc_pos.saturating_add(2_usize)
        }
        b'/' => {
            out.push('/');
            esc_pos.saturating_add(2_usize)
        }
        b'b' => {
            out.push('\u{08}');
            esc_pos.saturating_add(2_usize)
        }
        b'f' => {
            out.push('\u{0C}');
            esc_pos.saturating_add(2_usize)
        }
        b'n' => {
            out.push('\n');
            esc_pos.saturating_add(2_usize)
        }
        b'r' => {
            out.push('\r');
            esc_pos.saturating_add(2_usize)
        }
        b't' => {
            out.push('\t');
            esc_pos.saturating_add(2_usize)
        }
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
                if let Some(ch) = char::from_u32(combined) {
                    out.push(ch);
                }
                return low_hex.saturating_add(4_usize);
            }
            if let Some(ch) = char::from_u32(code) {
                out.push(ch);
            }
            after_first
        }
        _ => esc_pos.saturating_add(2_usize),
    }
}

/// Decode a validated escaped JSON string inner slice (without quotes) into `out`.
pub(super) fn decode_json_string_into(inner: &str, out: &mut String) {
    let bytes = inner.as_bytes();
    out.reserve(bytes.len());
    let mut chunk_start = 0_usize;
    let mut idx = 0_usize;
    while let Some(&byte) = bytes.get(idx) {
        if byte == b'\\' {
            if let Some(prefix) = inner.get(chunk_start..idx) {
                out.push_str(prefix);
            }
            idx = decode_one_escape(bytes, idx, out);
            chunk_start = idx;
            continue;
        }
        idx = idx.saturating_add(1_usize);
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
    /// Borrow the decoded UTF-8 string slice.
    #[inline]
    fn as_str(&self) -> &str {
        match self {
            Self::Borrowed(text) => text,
            Self::Owned(text) => text.as_str(),
        }
    }

    /// Convert into `SyntaxValue::Text`.
    #[inline]
    fn into_syntax_value(self) -> SyntaxValue {
        match self {
            Self::Borrowed(text) => SyntaxValue::Text(text.into()),
            Self::Owned(text) => SyntaxValue::Text(text.into()),
        }
    }
}

/// Decode a `FlatKind::String` node with zero allocation when unescaped.
#[inline]
fn decode_string_node(flat: FlatJsonNode, source: SourceText<'_>) -> DecodedString<'_> {
    let inner = string_inner_slice(flat, source);
    match flat.escaped {
        EscapePresence::Plain => DecodedString::Borrowed(inner),
        EscapePresence::Escaped => {
            let mut out = String::with_capacity(inner.len());
            decode_json_string_into(inner, &mut out);
            DecodedString::Owned(out)
        }
    }
}

/// Inspect a `FlatKind::String` node's decoded UTF-8 bytes without holding a `RefCell` borrow across `inspect`.
#[inline]
fn inspect_string_bytes<R>(
    flat: FlatJsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let inner = string_inner_slice(flat, source);
    match flat.escaped {
        EscapePresence::Plain => FactBytesMatch::Found(inspect(inner.as_bytes())),
        EscapePresence::Escaped => {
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
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    match flat.kind {
        FlatKind::Member => {
            let key_idx = schemas::u32_to_usize(node.0.saturating_add(1_u32));
            let Some(&key_flat) = nodes.get(key_idx) else {
                return FactBytesMatch::Absent;
            };
            inspect_string_bytes(key_flat, source, scratch, inspect)
        }
        FlatKind::String => inspect_string_bytes(flat, source, scratch, inspect),
        FlatKind::Number => FactBytesMatch::Found(inspect(raw_slice(flat, source).as_bytes())),
        FlatKind::Boolean => {
            let slice = raw_slice(flat, source);
            let literal: &[u8] = if slice.starts_with('t') {
                b"true"
            } else {
                b"false"
            };
            FactBytesMatch::Found(inspect(literal))
        }
        FlatKind::Null => FactBytesMatch::Found(inspect(b"null")),
        FlatKind::JsonText | FlatKind::Object | FlatKind::Array => FactBytesMatch::Absent,
    }
}

/// Zero-alloc `with_fact_bytes` fast path for `StringDecoded`.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    if flat.kind != FlatKind::String {
        return FactBytesMatch::Absent;
    }
    inspect_string_bytes(flat, source, scratch, inspect)
}

/// Zero-alloc `with_fact_bytes` fast path for `NumericDigits`.
#[inline]
pub(in super::super) fn with_numeric_digits_bytes<R>(
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    if flat.kind != FlatKind::Number {
        return FactBytesMatch::Absent;
    }
    FactBytesMatch::Found(inspect(raw_slice(flat, source).as_bytes()))
}

/// Resolve node-local JSON syntax facts directly from a flat `JsonNode`.
pub(in super::super) fn node_local_fact(
    nodes: &[FlatJsonNode],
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
        SyntaxProperty::ExpressionKey => expression_key(nodes, node, source),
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
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    match flat.kind {
        FlatKind::Member => {
            let key_idx = schemas::u32_to_usize(node.0.saturating_add(1_u32));
            let Some(&key_flat) = nodes.get(key_idx) else {
                return Err(FactMiss::Inapplicable);
            };
            Ok(decode_string_node(key_flat, source).into_syntax_value())
        }
        FlatKind::String => Ok(decode_string_node(flat, source).into_syntax_value()),
        FlatKind::Number => Ok(SyntaxValue::Text(raw_slice(flat, source).into())),
        FlatKind::Boolean => {
            let slice = raw_slice(flat, source);
            let literal = if slice.starts_with('t') {
                "true"
            } else {
                "false"
            };
            Ok(SyntaxValue::Text(literal.into()))
        }
        FlatKind::Null => Ok(SyntaxValue::Text("null".into())),
        FlatKind::JsonText | FlatKind::Object | FlatKind::Array => Err(FactMiss::Inapplicable),
    }
}

/// Decoded, raw, or escaped facts for JSON string literals and member keys.
fn string_fact(
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    if flat.kind != FlatKind::String {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringDecoded {
        return Ok(decode_string_node(flat, source).into_syntax_value());
    }
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Number(0_i64.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let is_escaped = matches!(flat.escaped, EscapePresence::Escaped);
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
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    if flat.kind != FlatKind::Number {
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
fn expression_key(
    nodes: &[FlatJsonNode],
    node: JsonNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Inapplicable);
    };
    if flat.kind == FlatKind::JsonText {
        return Err(FactMiss::Inapplicable);
    }
    let mut buf = String::new();
    if flat.kind == FlatKind::Member {
        let key_idx = node.0.saturating_add(1_u32);
        let val_idx = node.0.saturating_add(2_u32);
        if let Some(&key_flat) = nodes.get(schemas::u32_to_usize(key_idx)) {
            let decoded = decode_string_node(key_flat, source);
            write_canonical_string(decoded.as_str(), &mut buf);
        }
        buf.push(':');
        write_canonical_value(nodes, val_idx, source, &mut buf);
    } else {
        write_canonical_value(nodes, node.0, source, &mut buf);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: buf.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// One pending work item for iterative canonical JSON serialization.
enum CanonicalStep<'a> {
    /// Serialize the flat JSON node at this preorder index.
    Node(u32),
    /// Emit a literal delimiter.
    Punct(&'static str),
    /// Emit an escaped property key followed by `:`.
    Key(DecodedString<'a>),
}

/// Push canonical serialization steps for a JSON array onto `stack`.
fn push_array_steps(
    nodes: &[FlatJsonNode],
    array_idx: u32,
    subtree_end: u32,
    stack: &mut Vec<CanonicalStep<'_>>,
) {
    let mut elems = Vec::new();
    let mut child = array_idx.saturating_add(1_u32);
    while child < subtree_end {
        elems.push(child);
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        child = child_flat.subtree_end;
    }
    stack.push(CanonicalStep::Punct("]"));
    for (idx, elem_idx) in elems.into_iter().enumerate().rev() {
        stack.push(CanonicalStep::Node(elem_idx));
        if idx > 0_usize {
            stack.push(CanonicalStep::Punct(","));
        }
    }
}

/// Push canonical serialization steps for a JSON object (sorted by decoded key) onto `stack`.
fn push_object_steps<'a>(
    nodes: &[FlatJsonNode],
    object_idx: u32,
    subtree_end: u32,
    source: SourceText<'a>,
    stack: &mut Vec<CanonicalStep<'a>>,
) {
    let mut members: Vec<(DecodedString<'a>, u32, u32)> = Vec::new();
    let mut member_idx = object_idx.saturating_add(1_u32);
    while member_idx < subtree_end {
        let Some(&member_flat) = nodes.get(schemas::u32_to_usize(member_idx)) else {
            break;
        };
        let key_idx = member_idx.saturating_add(1_u32);
        let val_idx = member_idx.saturating_add(2_u32);
        if let Some(&key_flat) = nodes.get(schemas::u32_to_usize(key_idx)) {
            members.push((
                decode_string_node(key_flat, source),
                member_flat.start,
                val_idx,
            ));
        }
        member_idx = member_flat.subtree_end;
    }
    members.sort_unstable_by(|lhs, rhs| {
        lhs.0
            .as_str()
            .cmp(rhs.0.as_str())
            .then_with(|| lhs.1.cmp(&rhs.1))
    });
    stack.push(CanonicalStep::Punct("}"));
    for (idx, (key, _, val_idx)) in members.into_iter().enumerate().rev() {
        stack.push(CanonicalStep::Node(val_idx));
        stack.push(CanonicalStep::Key(key));
        if idx > 0_usize {
            stack.push(CanonicalStep::Punct(","));
        }
    }
}

/// Serialize the node at `root_idx` into a deterministic, whitespace-free canonical JSON key.
fn write_canonical_value(
    nodes: &[FlatJsonNode],
    root_idx: u32,
    source: SourceText<'_>,
    out: &mut String,
) {
    let mut stack = vec![CanonicalStep::Node(root_idx)];
    while let Some(step) = stack.pop() {
        match step {
            CanonicalStep::Punct(text) => out.push_str(text),
            CanonicalStep::Key(name) => {
                write_canonical_string(name.as_str(), out);
                out.push(':');
            }
            CanonicalStep::Node(node_idx) => {
                let Some(&flat) = nodes.get(schemas::u32_to_usize(node_idx)) else {
                    continue;
                };
                match flat.kind {
                    FlatKind::String => {
                        let decoded = decode_string_node(flat, source);
                        write_canonical_string(decoded.as_str(), out);
                    }
                    FlatKind::Number => {
                        out.push_str("n:");
                        out.push_str(raw_slice(flat, source));
                    }
                    FlatKind::Boolean => {
                        let raw = raw_slice(flat, source);
                        out.push_str(if raw.starts_with('t') {
                            "b:true"
                        } else {
                            "b:false"
                        });
                    }
                    FlatKind::Null => out.push_str("null"),
                    FlatKind::Array => {
                        out.push('[');
                        push_array_steps(nodes, node_idx, flat.subtree_end, &mut stack);
                    }
                    FlatKind::Object => {
                        out.push('{');
                        push_object_steps(nodes, node_idx, flat.subtree_end, source, &mut stack);
                    }
                    FlatKind::JsonText | FlatKind::Member => {}
                }
            }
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
