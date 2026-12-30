//! Pure node-local JSON literal, static-name, numeric, and string facts over flat nodes.

use super::super::constants::{EMPTY_TEXT, JSON_DECIMAL_RADIX, LIT_FALSE, LIT_NULL, LIT_TRUE};
use super::super::schemas;
use super::super::types::{
    DecodedChar, EscapedBytes, FactMiss, HexCodeUnit, JsonNode, JsonNumberForm, JsonText,
    JsonTextBuf, JsoncEscapePos, SourceText,
};
use crate::domain::fields::types::Field;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatOrderValue, SignedIntOrder, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, OperatorTag, SyntaxToken,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, Offset, SyntaxProperty};
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonEscapeState, JsonField, JsonNodeKind};

/// Immutable capability contract for the JSON/JSONC adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
        - SyntaxProperty::RangeStart
        - SyntaxProperty::RangeEnd
        - SyntaxProperty::DecorationTarget
        - SyntaxProperty::DecorationArguments
        - SyntaxProperty::DecorationItem
        - SyntaxProperty::BindingId
        - SyntaxProperty::BindingKind
        - SyntaxProperty::BindingState
        - SyntaxProperty::BindingAccess
        - SyntaxProperty::BindingReads
        - SyntaxProperty::BindingWrites
        - SyntaxProperty::BindingDepth
        - SyntaxProperty::BindingValueReads
        - SyntaxProperty::BindingDeclaration
        - SyntaxProperty::BindingTarget
        - SyntaxProperty::ConstantKey
        - SyntaxProperty::ScopeId
        - SyntaxProperty::FlowReachable
        - SyntaxProperty::FlowImplicitReturn
        - SyntaxProperty::FlowPath
        - SyntaxProperty::PatternStatus
        - SyntaxProperty::PatternFlags
        - SyntaxProperty::PatternCharacter
        - SyntaxProperty::PatternClass
        - SyntaxProperty::PatternSequence
        - SyntaxProperty::PatternIssue
        - SyntaxProperty::PatternReference;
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
pub(super) fn raw_slice<'a>(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'a>,
) -> JsonText<'a> {
    let start = schemas::u32_to_usize(u32::from(flat.start()));
    let end = schemas::u32_to_usize(u32::from(flat.end()));
    let mut text = EMPTY_TEXT;
    if let Some(sub) = source.0.get(start..end) {
        text = sub;
    }
    JsonText(text)
}

/// Borrowed raw content between quotes for a string literal node.
#[inline]
pub(super) fn string_inner_slice<'a>(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'a>,
) -> JsonText<'a> {
    let start = schemas::u32_to_usize(u32::from(flat.start())).saturating_add(1_usize);
    let end = schemas::u32_to_usize(u32::from(flat.end())).saturating_sub(1_usize);
    let mut text = EMPTY_TEXT;
    if let Some(sub) = source.0.get(start..end) {
        text = sub;
    }
    JsonText(text)
}

/// Parse 4 ASCII hex digits starting at `pos` inside a validated JSON string body.
fn decode_hex4(bytes: EscapedBytes<'_>, pos: JsoncEscapePos) -> HexCodeUnit {
    let Some(slice) = bytes.0.get(pos.0..pos.0.saturating_add(4_usize)) else {
        return HexCodeUnit(0_u32);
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
    HexCodeUnit(acc)
}

/// Decoded character and next byte index produced by one JSON backslash escape sequence.
enum DecodedEscape {
    /// Emitted scalar value and the byte offset immediately after the escape.
    Char(DecodedChar, JsoncEscapePos),
    /// Malformed or truncated escape advancing directly to `next_pos`.
    Skip(JsoncEscapePos),
}

/// Decode one validated escape sequence at `bytes[esc_pos] == b'\\'`.
fn decode_one_escape(bytes: EscapedBytes<'_>, esc_pos: JsoncEscapePos) -> DecodedEscape {
    let Some(&kind) = bytes.0.get(esc_pos.0.saturating_add(1_usize)) else {
        return DecodedEscape::Skip(JsoncEscapePos(bytes.0.len()));
    };
    let two_past = JsoncEscapePos(esc_pos.0.saturating_add(2_usize));
    match kind {
        b'"' => DecodedEscape::Char(DecodedChar('"'), two_past),
        b'\\' => DecodedEscape::Char(DecodedChar('\\'), two_past),
        b'/' => DecodedEscape::Char(DecodedChar('/'), two_past),
        b'b' => DecodedEscape::Char(DecodedChar('\u{08}'), two_past),
        b'f' => DecodedEscape::Char(DecodedChar('\u{0C}'), two_past),
        b'n' => DecodedEscape::Char(DecodedChar('\n'), two_past),
        b'r' => DecodedEscape::Char(DecodedChar('\r'), two_past),
        b't' => DecodedEscape::Char(DecodedChar('\t'), two_past),
        b'u' => {
            let hex_pos = two_past;
            let code = decode_hex4(bytes, hex_pos).0;
            let after_first = JsoncEscapePos(hex_pos.0.saturating_add(4_usize));
            if (0xD800_u32..=0xDBFF_u32).contains(&code) {
                let low_hex = JsoncEscapePos(after_first.0.saturating_add(2_usize));
                let low = decode_hex4(bytes, low_hex).0;
                let combined = 0x10000_u32
                    .saturating_add((code.saturating_sub(0xD800_u32)) << 10_u32)
                    .saturating_add(low.saturating_sub(0xDC00_u32));
                let next_pos = JsoncEscapePos(low_hex.0.saturating_add(4_usize));
                return match char::from_u32(combined) {
                    Some(ch) => DecodedEscape::Char(DecodedChar(ch), next_pos),
                    None => DecodedEscape::Skip(next_pos),
                };
            }
            match char::from_u32(code) {
                Some(ch) => DecodedEscape::Char(DecodedChar(ch), after_first),
                None => DecodedEscape::Skip(after_first),
            }
        }
        _ => DecodedEscape::Skip(two_past),
    }
}

/// Decode a validated escaped JSON string inner slice (without quotes) into `out`.
pub(in super::super) fn decode_json_string_into(inner: JsonText<'_>, out: &mut JsonTextBuf) {
    let bytes = inner.0.as_bytes();
    out.0.reserve(bytes.len());
    let mut chunk_start = 0_usize;
    let mut skip_until = 0_usize;
    for (idx, &byte) in bytes.iter().enumerate() {
        if idx < skip_until || byte != b'\\' {
            continue;
        }
        if let Some(prefix) = inner.0.get(chunk_start..idx) {
            out.0.push_str(prefix);
        }
        let next_pos = match decode_one_escape(EscapedBytes(bytes), JsoncEscapePos(idx)) {
            DecodedEscape::Char(ch, next) => {
                out.0.push(ch.0);
                next.0
            }
            DecodedEscape::Skip(next) => next.0,
        };
        chunk_start = next_pos;
        skip_until = next_pos;
    }
    if let Some(tail) = inner.0.get(chunk_start..) {
        out.0.push_str(tail);
    }
}

/// Borrowed or freshly decoded UTF-8 string value for a JSON string node.
enum DecodedString<'a> {
    /// Unescaped string slice borrowed directly from source text.
    Borrowed(JsonText<'a>),
    /// Decoded string allocated only when backslash escapes are present.
    Owned(JsonTextBuf),
}

impl DecodedString<'_> {
    /// Convert into `SyntaxValue::Text`.
    #[inline]
    fn into_syntax_value(self) -> SyntaxValue {
        match self {
            Self::Borrowed(text) => SyntaxValue::Text(text.0.into()),
            Self::Owned(text) => SyntaxValue::Text(text.0.into()),
        }
    }
}

/// Decode a string node with zero allocation when unescaped.
#[inline]
fn decode_string_node<'a>(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'a>,
) -> DecodedString<'a> {
    let inner = string_inner_slice(flat, source);
    match flat.kind().escape_state() {
        JsonEscapeState::Plain => DecodedString::Borrowed(inner),
        JsonEscapeState::Escaped => {
            let mut out = JsonTextBuf(String::with_capacity(inner.0.len()));
            decode_json_string_into(inner, &mut out);
            DecodedString::Owned(out)
        }
    }
}

/// Zero-copy fast-path lookup for byte-inspectable string/name/digit facts.
pub(in super::super) enum BorrowedFact<'a> {
    /// Fact does not apply to this node.
    Absent,
    /// Fact bytes can be borrowed directly without decoding.
    Direct(JsonText<'a>),
    /// Fact requires backslash escape decoding of this inner JSON string slice.
    Escaped(JsonText<'a>),
}

/// Resolve `StaticName` for `with_fact_bytes` without touching scratch unless escaped.
#[inline]
pub(in super::super) fn static_name_lookup<'a>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'a>,
) -> BorrowedFact<'a> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return BorrowedFact::Absent;
    };
    match flat.kind() {
        JsonNodeKind::Member => {
            let key_idx = schemas::u32_to_usize(node.0.saturating_add(1_u32));
            let Some(&key_flat) = nodes.get(key_idx) else {
                return BorrowedFact::Absent;
            };
            string_lookup_flat(key_flat, source)
        }
        JsonNodeKind::String | JsonNodeKind::EscapedString => string_lookup_flat(flat, source),
        JsonNodeKind::Number => BorrowedFact::Direct(raw_slice(flat, source)),
        JsonNodeKind::Boolean => {
            let literal = if raw_slice(flat, source).0.starts_with('t') {
                LIT_TRUE
            } else {
                LIT_FALSE
            };
            BorrowedFact::Direct(JsonText(literal))
        }
        JsonNodeKind::Null => BorrowedFact::Direct(JsonText(LIT_NULL)),
        JsonNodeKind::JsonText | JsonNodeKind::Object | JsonNodeKind::Array => BorrowedFact::Absent,
    }
}

/// Resolve `StringDecoded` for `with_fact_bytes` without touching scratch unless escaped.
#[inline]
pub(in super::super) fn string_decoded_lookup<'a>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'a>,
) -> BorrowedFact<'a> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return BorrowedFact::Absent;
    };
    if matches!(
        flat.kind(),
        JsonNodeKind::String | JsonNodeKind::EscapedString
    ) {
        string_lookup_flat(flat, source)
    } else {
        BorrowedFact::Absent
    }
}

/// Resolve `NumericDigits` for `with_fact_bytes` directly from source text.
#[inline]
pub(in super::super) fn numeric_digits_lookup<'a>(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    source: SourceText<'a>,
) -> BorrowedFact<'a> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return BorrowedFact::Absent;
    };
    if flat.kind() != JsonNodeKind::Number {
        return BorrowedFact::Absent;
    }
    BorrowedFact::Direct(raw_slice(flat, source))
}

/// Classify a string literal node as directly borrowable or requiring escape decoding.
#[inline]
fn string_lookup_flat<'a>(
    flat: FlatNode<JsonNodeKind, JsonField>,
    source: SourceText<'a>,
) -> BorrowedFact<'a> {
    let inner = string_inner_slice(flat, source);
    match flat.kind().escape_state() {
        JsonEscapeState::Plain => BorrowedFact::Direct(inner),
        JsonEscapeState::Escaped => BorrowedFact::Escaped(inner),
    }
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
        SyntaxProperty::ExpressionPure => Ok(SyntaxValue::Number(1_i64.into())),
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::NumericSuffix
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
        JsonNodeKind::Number => Ok(SyntaxValue::Text(raw_slice(flat, source).0.into())),
        JsonNodeKind::Boolean => {
            let slice = raw_slice(flat, source);
            let literal = if slice.0.starts_with('t') {
                LIT_TRUE
            } else {
                LIT_FALSE
            };
            Ok(SyntaxValue::Text(literal.into()))
        }
        JsonNodeKind::Null => Ok(SyntaxValue::Text(LIT_NULL.into())),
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
fn classify_number(raw: JsonText<'_>) -> JsonNumberForm {
    if raw.0.contains(['.', 'e', 'E']) {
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
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if property == SyntaxProperty::NumericFloat {
        let is_float = matches!(form, JsonNumberForm::Float);
        return Ok(SyntaxValue::Number(i64::from(is_float).into()));
    }
    if property == SyntaxProperty::NumericValue {
        if form != JsonNumberForm::Integer {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = raw.0.parse::<i64>().map_err(|err| {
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

/// Build `NodeFacts` directly from a flat JSON node, BOM shift, and total source length.
#[inline]
pub(in super::super) fn flat_node_facts(
    flat: FlatNode<JsonNodeKind, JsonField>,
    bom: Offset,
    source_len: Offset,
) -> NodeFacts {
    NodeFacts {
        kind: schemas::flat_kind_bits(flat.kind()),
        field: schemas::flat_field_code(flat.field()),
        tag: OperatorTag::Absent,
        span: schemas::flat_node_span(flat, bom, source_len),
    }
}

/// Resolve a token-level property owned by `owner` inside a JSON document.
pub(in super::super) fn token_fact_value(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    owner: JsonNode,
    token: SyntaxToken,
    source: SourceText<'_>,
    bom: Offset,
    source_len: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    let owner_span = schemas::node_span(nodes, owner, bom, source_len);
    if token.span.start < owner_span.start || token.span.end > owner_span.end {
        return Ok(SyntaxValue::Absent);
    }
    if property == SyntaxProperty::StaticName {
        let shift = schemas::u32_to_usize(u32::from(bom));
        let start = schemas::u32_to_usize(u32::from(token.span.start)).saturating_sub(shift);
        let end = schemas::u32_to_usize(u32::from(token.span.end)).saturating_sub(shift);
        let text_val = if let Some(text) = source.0.get(start..end) {
            SyntaxValue::Text(text.into())
        } else {
            SyntaxValue::Absent
        };
        Ok(text_val)
    } else {
        Err(WalkError::Unsupported)
    }
}

/// Build a lexicographically sortable numeric key for a JSON number literal.
fn numeric_order_key(raw: JsonText<'_>, form: JsonNumberForm) -> Result<SyntaxValue, FactMiss> {
    match form {
        JsonNumberForm::Integer => {
            let signed = raw.0.parse::<i128>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Overflow
            })?;
            Ok(SyntaxValue::from(SignedIntOrder(signed)))
        }
        JsonNumberForm::Float => {
            let parsed = raw.0.parse::<f64>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Inapplicable
            })?;
            Ok(SyntaxValue::from(FloatOrderValue(parsed)))
        }
    }
}

/// Whether `property` is supported by the JSON/JSONC adapter (`Flag::Lowered` returns `WalkError::Unsupported`).
#[inline]
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::QualifiedName
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Append all direct AST children of `node` into `out`.
pub(in super::super) fn push_children(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    out: &mut Vec<JsonNode>,
) {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let end_idx = u32::from(flat.subtree_end());
    let mut child = node.0.saturating_add(1_u32);
    while child < end_idx {
        out.push(JsonNode(child));
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        child = u32::from(child_flat.subtree_end());
    }
}

/// Resolve the unique named field child of `node` for `field`.
#[inline]
pub(in super::super) fn find_field_child(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    field: FieldCode,
) -> FieldChild<JsonNode> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FieldChild::Absent;
    };
    let name_code = FieldCode::from(Field::Name);
    let value_code = FieldCode::from(Field::Value);
    let end_idx = u32::from(flat.subtree_end());
    match flat.kind() {
        JsonNodeKind::JsonText if field == value_code => {
            if end_idx > 1_u32 {
                FieldChild::Single(JsonNode(1_u32))
            } else {
                FieldChild::Absent
            }
        }
        JsonNodeKind::Member if field == name_code => {
            FieldChild::Single(JsonNode(node.0.saturating_add(1_u32)))
        }
        JsonNodeKind::Member if field == value_code => {
            let val_idx = node.0.saturating_add(2_u32);
            if val_idx < end_idx {
                FieldChild::Single(JsonNode(val_idx))
            } else {
                FieldChild::Absent
            }
        }
        JsonNodeKind::JsonText
        | JsonNodeKind::Object
        | JsonNodeKind::Member
        | JsonNodeKind::Array
        | JsonNodeKind::String
        | JsonNodeKind::EscapedString
        | JsonNodeKind::Number
        | JsonNodeKind::Boolean
        | JsonNodeKind::Null => FieldChild::Absent,
    }
}
