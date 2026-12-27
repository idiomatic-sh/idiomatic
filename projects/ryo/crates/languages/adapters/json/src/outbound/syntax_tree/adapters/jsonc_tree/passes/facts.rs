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
    let mut text = "";
    if let Some(sub) = source.0.get(start..end) {
        text = sub;
    }
    text
}

/// Borrowed raw content between quotes for a `FlatKind::String` node.
#[inline]
pub(super) fn string_inner_slice(flat: FlatJsonNode, source: SourceText<'_>) -> &str {
    let start = schemas::u32_to_usize(flat.start).saturating_add(1_usize);
    let end = schemas::u32_to_usize(flat.end).saturating_sub(1_usize);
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
    let mut writer = CanonicalWriter {
        nodes,
        source,
        out: String::with_capacity(32_usize),
        decode_scratch: String::new(),
        key_arena: String::new(),
        members: Vec::new(),
    };
    writer.prepare_sorted_members(node.0, flat.subtree_end);

    let mut stack = Vec::with_capacity(16_usize);
    if flat.kind == FlatKind::Member {
        stack.push(CanonicalStep::Node(node.0.saturating_add(2_u32)));
        stack.push(CanonicalStep::KeyNode(node.0.saturating_add(1_u32)));
    } else {
        stack.push(CanonicalStep::Node(node.0));
    }
    while let Some(step) = stack.pop() {
        match step {
            CanonicalStep::Punct(text) => writer.out.push_str(text),
            CanonicalStep::StringNode(str_idx) => {
                if let Some(&str_flat) = writer.nodes.get(schemas::u32_to_usize(str_idx)) {
                    writer.write_string_flat(str_flat);
                }
            }
            CanonicalStep::KeyNode(key_idx) => {
                if let Some(&key_flat) = writer.nodes.get(schemas::u32_to_usize(key_idx)) {
                    writer.write_string_flat(key_flat);
                }
                writer.out.push(':');
            }
            CanonicalStep::ArrayNext { child, end } => {
                if child < end
                    && let Some(&child_flat) = writer.nodes.get(schemas::u32_to_usize(child))
                {
                    if child_flat.subtree_end < end {
                        stack.push(CanonicalStep::ArrayNext {
                            child: child_flat.subtree_end,
                            end,
                        });
                        stack.push(CanonicalStep::Punct(","));
                    }
                    stack.push(CanonicalStep::Node(child));
                }
            }
            CanonicalStep::ObjectEmit { obj_idx, idx } => {
                if let Some(&(_, _, _, _, key_idx, val_idx)) = writer.members.get(idx) {
                    let next_idx = idx.saturating_add(1_usize);
                    if writer
                        .members
                        .get(next_idx)
                        .is_some_and(|entry| entry.0 == obj_idx)
                    {
                        stack.push(CanonicalStep::ObjectEmit {
                            obj_idx,
                            idx: next_idx,
                        });
                        stack.push(CanonicalStep::Punct(","));
                    }
                    stack.push(CanonicalStep::Node(val_idx));
                    stack.push(CanonicalStep::KeyNode(key_idx));
                }
            }
            CanonicalStep::Node(node_idx) => writer.expand_node(node_idx, &mut stack),
        }
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: writer.out.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// One pending work item for single-worklist canonical JSON serialization.
enum CanonicalStep {
    /// Serialize the flat JSON node at this preorder index.
    Node(u32),
    /// Emit a quoted canonical string for the `FlatKind::String` node at this index.
    StringNode(u32),
    /// Emit a literal delimiter.
    Punct(&'static str),
    /// Emit the escaped property key for the `FlatKind::String` node at `key_idx` followed by `:`.
    KeyNode(u32),
    /// Advance through array element children in forward preorder order.
    ArrayNext {
        /// Preorder index of the next array element child.
        child: u32,
        /// Exclusive subtree end index of the enclosing array.
        end: u32,
    },
    /// Emit one pre-sorted object member at `idx` belonging to `obj_idx`.
    ObjectEmit {
        /// Preorder index of the owning `FlatKind::Object` node.
        obj_idx: u32,
        /// Index into the sorted `CanonicalWriter::members` slice.
        idx: usize,
    },
}

/// Reusable state for two-phase flat canonical JSON expression-key serialization.
struct CanonicalWriter<'a> {
    /// Borrowed flat preorder JSON nodes.
    nodes: &'a [FlatJsonNode],
    /// Borrowed JSON source text.
    source: SourceText<'a>,
    /// Accumulated canonical JSON key output.
    out: String,
    /// Scratch buffer decoding one escaped string at a time.
    decode_scratch: String,
    /// Scratch arena holding decoded object member keys for sorting.
    key_arena: String,
    /// Sorted `(obj_idx, key_start, key_end, member_start, key_idx, val_idx)` entries.
    members: Vec<(u32, usize, usize, u32, u32, u32)>,
}

impl CanonicalWriter<'_> {
    /// Pre-collect and canonically sort all object members within `[start, end)`.
    fn prepare_sorted_members(&mut self, start: u32, end: u32) {
        let mut open_objects: Vec<(u32, u32)> = Vec::with_capacity(8_usize);
        let mut cur = start;
        while cur < end {
            if let Some(&(_, obj_end)) = open_objects.last()
                && obj_end <= cur
            {
                if open_objects.pop().is_none() {
                    break;
                }
                continue;
            }
            if let Some(&cur_flat) = self.nodes.get(schemas::u32_to_usize(cur)) {
                if cur_flat.kind == FlatKind::Object {
                    open_objects.push((cur, cur_flat.subtree_end));
                } else if cur_flat.kind == FlatKind::Member
                    && let Some(&(obj_idx, _)) = open_objects.last()
                {
                    let key_idx = cur.saturating_add(1_u32);
                    if let Some(&key_flat) = self.nodes.get(schemas::u32_to_usize(key_idx)) {
                        let key_start = self.key_arena.len();
                        let inner = string_inner_slice(key_flat, self.source);
                        match key_flat.escaped {
                            EscapePresence::Plain => self.key_arena.push_str(inner),
                            EscapePresence::Escaped => {
                                decode_json_string_into(inner, &mut self.key_arena);
                            }
                        }
                        self.members.push((
                            obj_idx,
                            key_start,
                            self.key_arena.len(),
                            cur_flat.start,
                            key_idx,
                            cur.saturating_add(2_u32),
                        ));
                    }
                } else {
                    // Other flat node kinds do not register object members.
                }
            }
            cur = cur.saturating_add(1_u32);
        }
        let keys = self.key_arena.as_str();
        self.members.sort_unstable_by(|lhs, rhs| {
            let lhs_key = keys.get(lhs.1..lhs.2).map_or("", |sub| sub);
            let rhs_key = keys.get(rhs.1..rhs.2).map_or("", |sub| sub);
            lhs.0
                .cmp(&rhs.0)
                .then_with(|| lhs_key.cmp(rhs_key))
                .then_with(|| lhs.3.cmp(&rhs.3))
        });
    }

    /// Append the canonical quoted representation of one `FlatKind::String` node into `self.out`.
    fn write_string_flat(&mut self, flat: FlatJsonNode) {
        let inner = string_inner_slice(flat, self.source);
        let text = match flat.escaped {
            EscapePresence::Plain => inner,
            EscapePresence::Escaped => {
                self.decode_scratch.clear();
                if self.decode_scratch.capacity() > 512_usize {
                    self.decode_scratch.shrink_to(512_usize);
                }
                decode_json_string_into(inner, &mut self.decode_scratch);
                self.decode_scratch.as_str()
            }
        };
        self.out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                other => self.out.push(other),
            }
        }
        self.out.push('"');
    }

    /// Emit a leaf value directly or push container expansion steps onto `stack`.
    fn expand_node(&mut self, node_idx: u32, stack: &mut Vec<CanonicalStep>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node_idx)) else {
            return;
        };
        match flat.kind {
            FlatKind::String => stack.push(CanonicalStep::StringNode(node_idx)),
            FlatKind::Number => {
                self.out.push_str("n:");
                self.out.push_str(raw_slice(flat, self.source));
            }
            FlatKind::Boolean => {
                let raw = raw_slice(flat, self.source);
                self.out.push_str(if raw.starts_with('t') {
                    "b:true"
                } else {
                    "b:false"
                });
            }
            FlatKind::Null => self.out.push_str("null"),
            FlatKind::Array => {
                self.out.push('[');
                stack.push(CanonicalStep::Punct("]"));
                let first = node_idx.saturating_add(1_u32);
                if first < flat.subtree_end {
                    stack.push(CanonicalStep::ArrayNext {
                        child: first,
                        end: flat.subtree_end,
                    });
                }
            }
            FlatKind::Object => {
                self.out.push('{');
                stack.push(CanonicalStep::Punct("}"));
                let start = self.members.partition_point(|entry| entry.0 < node_idx);
                if self
                    .members
                    .get(start)
                    .is_some_and(|entry| entry.0 == node_idx)
                {
                    stack.push(CanonicalStep::ObjectEmit {
                        obj_idx: node_idx,
                        idx: start,
                    });
                }
            }
            FlatKind::JsonText | FlatKind::Member => {}
        }
    }
}
