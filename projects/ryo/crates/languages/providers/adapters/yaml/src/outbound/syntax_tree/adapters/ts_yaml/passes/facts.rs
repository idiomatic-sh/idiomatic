//! Pure YAML 1.2 scalar decoding, static-name, numeric, and expression-key facts over flat nodes.

use super::super::constants::FACT_SCRATCH_RETAIN_BYTES;
use super::super::schemas;
use super::super::types::{
    ChildHit, FactMiss, FlatYamlNode, ScalarText, SourceText, SpanError, YamlNode,
};
use super::{expr_key, scalar, scalar_schema};
use core::cell::RefCell;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    SyntaxValue, encode_float_order, encode_i128_order,
};
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, FieldChild};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_parser_yaml::{YamlBlockScalarInfo, YamlField, YamlNodeKind};

/// Immutable capability contract for the flat-preorder YAML 1.2 adapter.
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
        escape_introducers: EscapeIntroducers::HexUnicodeOrLineJoin,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Resolve node-local YAML syntax facts directly from a flat `YamlNode`.
pub(in super::super) fn node_local_fact(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
    expr_scratch: &RefCell<expr_key::ExprKeyScratch>,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StaticName {
        static_name(nodes, node_flag_bits, block_scalars, node.0, source)
    } else if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringRaw | SyntaxProperty::StringEscaped
    ) {
        string_fact(
            nodes,
            node_flag_bits,
            block_scalars,
            node.0,
            source,
            property,
        )
    } else if matches!(
        property,
        SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
    ) {
        numeric_fact(nodes, node.0, source, property)
    } else if property == SyntaxProperty::ExpressionKey {
        expr_key::expression_key(
            nodes,
            node_flag_bits,
            block_scalars,
            node.0,
            source,
            expr_scratch,
        )
    } else if property == SyntaxProperty::ExpressionPure {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Unwrap transparent YAML `block-node`, `flow-node`, and `plain-scalar` wrappers, returning `(idx, flat)`.
#[inline]
pub(super) fn unwrap_value_node(
    nodes: &[FlatYamlNode],
    mut idx: u32,
) -> Result<(u32, FlatYamlNode), FactMiss> {
    let Some(&first) = nodes.get(schemas::u32_to_usize(idx)) else {
        return Err(FactMiss::Invariant);
    };
    let mut flat = first;
    while matches!(
        flat.kind(),
        YamlNodeKind::BlockValue | YamlNodeKind::FlowValue | YamlNodeKind::PlainScalar
    ) {
        let ChildHit::Found(child_idx, _) = schemas::first_value_child(nodes, idx) else {
            return Ok((idx, flat));
        };
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child_idx)) else {
            return Err(FactMiss::Invariant);
        };
        idx = child_idx;
        flat = child_flat;
    }
    Ok((idx, flat))
}

/// Borrow or decode a YAML scalar node (including through `block-node` / `flow-node` / `plain-scalar` wrappers).
#[inline]
pub(super) fn decode_scalar<'a>(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    mut idx: u32,
    source: SourceText<'a>,
) -> Result<ScalarText<'a>, FactMiss> {
    let Some(&first) = nodes.get(schemas::u32_to_usize(idx)) else {
        return Err(FactMiss::Invariant);
    };
    let mut flat = first;
    while matches!(
        flat.kind(),
        YamlNodeKind::BlockValue | YamlNodeKind::FlowValue
    ) {
        let ChildHit::Found(child_idx, _) = schemas::first_value_child(nodes, idx) else {
            return Err(FactMiss::Inapplicable);
        };
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child_idx)) else {
            return Err(FactMiss::Invariant);
        };
        idx = child_idx;
        flat = child_flat;
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::BooleanScalar
            | YamlNodeKind::NullScalar
            | YamlNodeKind::IntegerScalar
            | YamlNodeKind::FloatScalar
    ) {
        let raw = schemas::flat_text(flat, source).map_err(|SpanError| FactMiss::Invariant)?;
        return Ok(ScalarText::Borrowed(scalar::trim_ascii_yaml_ws_str(raw)));
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::PlainScalar | YamlNodeKind::StringScalar
    ) {
        let raw = schemas::flat_text(flat, source).map_err(|SpanError| FactMiss::Invariant)?;
        let trimmed = scalar::trim_ascii_yaml_ws_str(raw);
        return if schemas::node_has_flag(node_flag_bits, idx) == Flag::Raised {
            Ok(ScalarText::Owned(scalar::fold_plain_scalar(trimmed)))
        } else {
            Ok(ScalarText::Borrowed(trimmed))
        };
    }
    if flat.kind() == YamlNodeKind::DoubleQuoteScalar {
        let raw = schemas::flat_text(flat, source).map_err(|SpanError| FactMiss::Invariant)?;
        let body = raw
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or(FactMiss::Inapplicable)?;
        return if schemas::node_has_flag(node_flag_bits, idx) == Flag::Raised {
            scalar::decode_double_quoted(body).map(ScalarText::Owned)
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if flat.kind() == YamlNodeKind::SingleQuoteScalar {
        let raw = schemas::flat_text(flat, source).map_err(|SpanError| FactMiss::Invariant)?;
        let body = raw
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
            .ok_or(FactMiss::Inapplicable)?;
        return if schemas::node_has_flag(node_flag_bits, idx) == Flag::Raised {
            Ok(ScalarText::Owned(scalar::decode_single_quoted(body)))
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if flat.kind() == YamlNodeKind::BlockScalar {
        return scalar::decode_block_scalar(idx, flat, source, block_scalars)
            .map(ScalarText::Owned);
    }
    Err(FactMiss::Inapplicable)
}

/// Fill the reusable scratch buffer without holding a `RefCell` borrow across `inspect`.
#[inline]
fn with_scratch_bytes<R>(
    scratch: &RefCell<String>,
    fill: impl FnOnce(&mut String) -> Result<(), FactMiss>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> Result<FactBytesMatch<R>, WalkError> {
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let filled = fill(&mut buf);
    let outcome = match filled {
        Ok(()) => Ok(FactBytesMatch::Found(inspect(buf.as_bytes()))),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(FactBytesMatch::Absent),
        Err(FactMiss::Invariant) => Err(WalkError::Library),
    };
    if buf.capacity() > FACT_SCRATCH_RETAIN_BYTES {
        buf.clear();
        buf.shrink_to(FACT_SCRATCH_RETAIN_BYTES);
    }
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.capacity() {
        *slot = buf;
    }
    outcome
}

/// Inspect a YAML double- or single-quoted scalar node's decoded UTF-8 bytes.
#[inline]
fn inspect_quoted_scalar_bytes<R>(
    flat: FlatYamlNode,
    idx: u32,
    node_flag_bits: &[u64],
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> Result<FactBytesMatch<R>, WalkError> {
    let is_double = flat.kind() == YamlNodeKind::DoubleQuoteScalar;
    let quote_bytes: &[u8] = if is_double { b"\"" } else { b"'" };
    if schemas::node_has_flag(node_flag_bits, idx) == Flag::Lowered {
        let Ok(raw) = schemas::flat_bytes(flat, source) else {
            return Err(WalkError::Library);
        };
        let Some(body) = raw
            .strip_prefix(quote_bytes)
            .and_then(|rest| rest.strip_suffix(quote_bytes))
        else {
            return Ok(FactBytesMatch::Absent);
        };
        return Ok(FactBytesMatch::Found(inspect(body)));
    }
    let Ok(raw) = schemas::flat_text(flat, source) else {
        return Err(WalkError::Library);
    };
    let quote_char = if is_double { '"' } else { '\'' };
    let Some(body) = raw
        .strip_prefix(quote_char)
        .and_then(|rest| rest.strip_suffix(quote_char))
    else {
        return Ok(FactBytesMatch::Absent);
    };
    with_scratch_bytes(
        scratch,
        |buf| {
            if is_double {
                scalar::decode_double_quoted_into(body, buf)
            } else {
                scalar::decode_single_quoted_into(body, buf);
                Ok(())
            }
        },
        inspect,
    )
}

/// Inspect a YAML scalar node's decoded UTF-8 bytes without holding a `RefCell` borrow across `inspect`.
#[inline]
fn inspect_scalar_bytes<R>(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    mut idx: u32,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> Result<FactBytesMatch<R>, WalkError> {
    let Some(&first) = nodes.get(schemas::u32_to_usize(idx)) else {
        return Err(WalkError::Library);
    };
    let mut flat = first;
    while matches!(
        flat.kind(),
        YamlNodeKind::BlockValue | YamlNodeKind::FlowValue
    ) {
        let ChildHit::Found(child_idx, _) = schemas::first_value_child(nodes, idx) else {
            return Ok(FactBytesMatch::Absent);
        };
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child_idx)) else {
            return Err(WalkError::Library);
        };
        idx = child_idx;
        flat = child_flat;
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::BooleanScalar
            | YamlNodeKind::NullScalar
            | YamlNodeKind::IntegerScalar
            | YamlNodeKind::FloatScalar
    ) {
        let Ok(raw) = schemas::flat_bytes(flat, source) else {
            return Err(WalkError::Library);
        };
        return Ok(FactBytesMatch::Found(inspect(scalar::trim_ascii_yaml_ws(
            raw,
        ))));
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::PlainScalar | YamlNodeKind::StringScalar
    ) {
        if schemas::node_has_flag(node_flag_bits, idx) == Flag::Lowered {
            let Ok(raw) = schemas::flat_bytes(flat, source) else {
                return Err(WalkError::Library);
            };
            return Ok(FactBytesMatch::Found(inspect(scalar::trim_ascii_yaml_ws(
                raw,
            ))));
        }
        let Ok(raw) = schemas::flat_text(flat, source) else {
            return Err(WalkError::Library);
        };
        let trimmed = scalar::trim_ascii_yaml_ws_str(raw);
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::fold_plain_scalar_into(trimmed, buf);
                Ok(())
            },
            inspect,
        );
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::DoubleQuoteScalar | YamlNodeKind::SingleQuoteScalar
    ) {
        return inspect_quoted_scalar_bytes(flat, idx, node_flag_bits, source, scratch, inspect);
    }
    if flat.kind() == YamlNodeKind::BlockScalar {
        return with_scratch_bytes(
            scratch,
            |buf| scalar::decode_block_scalar_into(idx, flat, source, block_scalars, buf),
            inspect,
        );
    }
    Ok(FactBytesMatch::Absent)
}

/// Zero-alloc `with_fact_bytes` fast path for YAML `StaticName`.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> Result<FactBytesMatch<R>, WalkError> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(WalkError::Library);
    };
    if matches!(
        flat.kind(),
        YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
    ) {
        let FieldChild::Single(key_node) = schemas::pair_field_child(nodes, node.0, YamlField::Key)
        else {
            return Ok(FactBytesMatch::Absent);
        };
        return inspect_scalar_bytes(
            nodes,
            node_flag_bits,
            block_scalars,
            key_node.0,
            source,
            scratch,
            inspect,
        );
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Alias
            | YamlNodeKind::AliasName
            | YamlNodeKind::Tag
    ) {
        let Ok(raw) = schemas::flat_bytes(flat, source) else {
            return Err(WalkError::Library);
        };
        let stripped = raw
            .strip_prefix(b"&")
            .or_else(|| raw.strip_prefix(b"*"))
            .unwrap_or(raw);
        return Ok(FactBytesMatch::Found(inspect(stripped)));
    }
    inspect_scalar_bytes(
        nodes,
        node_flag_bits,
        block_scalars,
        node.0,
        source,
        scratch,
        inspect,
    )
}

/// Zero-alloc `with_fact_bytes` fast path for YAML `StringDecoded`.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    inspect: impl FnMut(&[u8]) -> R,
) -> Result<FactBytesMatch<R>, WalkError> {
    let (inner_idx, inner_flat) = match unwrap_value_node(nodes, node.0) {
        Ok(found) => found,
        Err(FactMiss::Invariant) => return Err(WalkError::Library),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => return Ok(FactBytesMatch::Absent),
    };
    if !matches!(
        inner_flat.kind(),
        YamlNodeKind::DoubleQuoteScalar
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::StringScalar
            | YamlNodeKind::PlainScalar
    ) {
        return Ok(FactBytesMatch::Absent);
    }
    inspect_scalar_bytes(
        nodes,
        node_flag_bits,
        block_scalars,
        inner_idx,
        source,
        scratch,
        inspect,
    )
}

/// Static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
fn static_name(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node_idx)) else {
        return Err(FactMiss::Invariant);
    };
    if matches!(
        flat.kind(),
        YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
    ) {
        let FieldChild::Single(key_node) =
            schemas::pair_field_child(nodes, node_idx, YamlField::Key)
        else {
            return Err(FactMiss::Inapplicable);
        };
        return decode_scalar(nodes, node_flag_bits, block_scalars, key_node.0, source)
            .map(ScalarText::into_syntax_value);
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Alias
            | YamlNodeKind::AliasName
            | YamlNodeKind::Tag
    ) {
        let raw = schemas::flat_text(flat, source).map_err(|SpanError| FactMiss::Invariant)?;
        let stripped = raw
            .strip_prefix('&')
            .or_else(|| raw.strip_prefix('*'))
            .unwrap_or(raw);
        return Ok(SyntaxValue::Text(stripped.into()));
    }
    decode_scalar(nodes, node_flag_bits, block_scalars, node_idx, source)
        .map(ScalarText::into_syntax_value)
}

/// Borrow trimmed numeric digits for zero-copy `NumericDigits` queries.
#[inline]
pub(in super::super) fn numeric_digits_str<'a>(
    nodes: &[FlatYamlNode],
    node: YamlNode,
    source: SourceText<'a>,
) -> Result<&'a str, FactMiss> {
    let (_, inner_flat) = unwrap_value_node(nodes, node.0)?;
    if !matches!(
        inner_flat.kind(),
        YamlNodeKind::IntegerScalar | YamlNodeKind::FloatScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(inner_flat, source).map_err(|SpanError| FactMiss::Invariant)?;
    Ok(scalar::trim_ascii_yaml_ws_str(raw))
}

/// Decoded, raw, or escaped facts for YAML scalar strings.
fn string_fact(
    nodes: &[FlatYamlNode],
    node_flag_bits: &[u64],
    block_scalars: &[YamlBlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (inner_idx, inner_flat) = unwrap_value_node(nodes, node_idx)?;
    if !matches!(
        inner_flat.kind(),
        YamlNodeKind::DoubleQuoteScalar
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::StringScalar
            | YamlNodeKind::PlainScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = !matches!(inner_flat.kind(), YamlNodeKind::DoubleQuoteScalar);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let has_escape = matches!(
            inner_flat.kind(),
            YamlNodeKind::DoubleQuoteScalar | YamlNodeKind::SingleQuoteScalar
        ) && u32::from(inner_flat.subtree_end()) > inner_idx.saturating_add(1_u32);
        return Ok(SyntaxValue::Number(i64::from(has_escape).into()));
    }
    decode_scalar(nodes, node_flag_bits, block_scalars, inner_idx, source)
        .map(ScalarText::into_syntax_value)
}

/// Numeric literal facts for YAML 1.2 integer and float scalars.
fn numeric_fact(
    nodes: &[FlatYamlNode],
    node_idx: u32,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (_, inner_flat) = unwrap_value_node(nodes, node_idx)?;
    if !matches!(
        inner_flat.kind(),
        YamlNodeKind::IntegerScalar | YamlNodeKind::FloatScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(inner_flat, source)
        .map_err(|SpanError| FactMiss::Invariant)?
        .trim();
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(inner_flat.kind() == YamlNodeKind::FloatScalar).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.starts_with(super::super::constants::HEX_PREFIX) {
            16_i64
        } else if raw.starts_with(super::super::constants::OCT_PREFIX) {
            8_i64
        } else {
            10_i64
        };
        return Ok(SyntaxValue::Number(radix.into()));
    }
    if property == SyntaxProperty::NumericValue {
        if inner_flat.kind() != YamlNodeKind::IntegerScalar {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = scalar_schema::parse_yaml_int(raw)?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(inner_flat.kind(), raw);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for a YAML numeric scalar.
fn numeric_order_key(kind: YamlNodeKind, raw: &str) -> Result<SyntaxValue, FactMiss> {
    if kind == YamlNodeKind::IntegerScalar {
        let signed = i128::from(scalar_schema::parse_yaml_int(raw)?);
        return Ok(encode_i128_order(signed));
    }
    let parsed = raw.parse::<f64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Inapplicable
    })?;
    Ok(encode_float_order(parsed))
}
