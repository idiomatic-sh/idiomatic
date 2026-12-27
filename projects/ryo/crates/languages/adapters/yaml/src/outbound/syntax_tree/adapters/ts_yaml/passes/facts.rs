//! Pure YAML 1.2 scalar decoding, static-name, numeric, and expression-key facts over flat nodes.

use super::super::constants::FACT_SCRATCH_RETAIN_BYTES;
use super::super::schemas;
use super::super::types::{
    BlockScalarInfo, ChildHit, FactMiss, FlatField, FlatKind, FlatYamlNode, NodeFlags, ScalarText,
    SourceText, YamlNode,
};
use super::{expr_key, scalar, scalar_schema};
use core::cell::RefCell;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, FieldChild};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{Flag, SyntaxProperty};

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

/// Resolve node-local YAML syntax facts directly from a flat `YamlNode`.
pub(in super::super) fn node_local_fact(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StaticName {
        static_name(nodes, block_scalars, node.0, source)
    } else if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringRaw | SyntaxProperty::StringEscaped
    ) {
        string_fact(nodes, block_scalars, node.0, source, property)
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
        expr_key::expression_key(nodes, block_scalars, node.0, source)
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
        return Err(FactMiss::Inapplicable);
    };
    let mut flat = first;
    while matches!(
        flat.kind,
        FlatKind::BlockValue | FlatKind::FlowValue | FlatKind::PlainScalar
    ) {
        let ChildHit::Found(child_idx, _) = schemas::first_value_child(nodes, idx) else {
            return Ok((idx, flat));
        };
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child_idx)) else {
            return Ok((idx, flat));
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
    block_scalars: &[BlockScalarInfo],
    mut idx: u32,
    source: SourceText<'a>,
) -> Result<ScalarText<'a>, FactMiss> {
    let Some(&first) = nodes.get(schemas::u32_to_usize(idx)) else {
        return Err(FactMiss::Inapplicable);
    };
    let mut flat = first;
    while matches!(flat.kind, FlatKind::BlockValue | FlatKind::FlowValue) {
        let ChildHit::Found(child_idx, _) = schemas::first_value_child(nodes, idx) else {
            return Err(FactMiss::Inapplicable);
        };
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child_idx)) else {
            return Err(FactMiss::Inapplicable);
        };
        idx = child_idx;
        flat = child_flat;
    }
    if matches!(
        flat.kind,
        FlatKind::PlainScalar
            | FlatKind::StringScalar
            | FlatKind::BooleanScalar
            | FlatKind::NullScalar
            | FlatKind::IntegerScalar
            | FlatKind::FloatScalar
    ) {
        let trimmed = schemas::flat_text(flat, source).trim_matches([' ', '\t', '\r', '\n']);
        return if flat.flags == NodeFlags::Multiline
            || scalar::plain_needs_folding(trimmed) == Flag::Raised
        {
            Ok(ScalarText::Owned(scalar::fold_plain_scalar(trimmed)))
        } else {
            Ok(ScalarText::Borrowed(trimmed))
        };
    }
    if flat.kind == FlatKind::DoubleQuoteScalar {
        let raw = schemas::flat_text(flat, source);
        let body = raw
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or(FactMiss::Inapplicable)?;
        return if flat.flags == NodeFlags::Escaped {
            scalar::decode_double_quoted(body).map(ScalarText::Owned)
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if flat.kind == FlatKind::SingleQuoteScalar {
        let raw = schemas::flat_text(flat, source);
        let body = raw
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
            .ok_or(FactMiss::Inapplicable)?;
        return if flat.flags == NodeFlags::Escaped {
            Ok(ScalarText::Owned(body.replace("''", "'")))
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if flat.kind == FlatKind::BlockScalar {
        return Ok(ScalarText::Owned(scalar::decode_block_scalar(
            idx,
            flat,
            source,
            block_scalars,
        )));
    }
    Err(FactMiss::Inapplicable)
}

/// Fill the reusable scratch buffer without holding a `RefCell` borrow across `inspect`.
#[inline]
fn with_scratch_bytes<R>(
    scratch: &RefCell<String>,
    fill: impl FnOnce(&mut String) -> Result<(), FactMiss>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let filled = fill(&mut buf);
    let outcome = match filled {
        Ok(()) => FactBytesMatch::Found(inspect(buf.as_bytes())),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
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

/// Inspect a YAML scalar node's decoded UTF-8 bytes without holding a `RefCell` borrow across `inspect`.
#[inline]
fn inspect_scalar_bytes<R>(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    mut idx: u32,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&first) = nodes.get(schemas::u32_to_usize(idx)) else {
        return FactBytesMatch::Absent;
    };
    let mut flat = first;
    while matches!(flat.kind, FlatKind::BlockValue | FlatKind::FlowValue) {
        let ChildHit::Found(child_idx, _) = schemas::first_value_child(nodes, idx) else {
            return FactBytesMatch::Absent;
        };
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child_idx)) else {
            return FactBytesMatch::Absent;
        };
        idx = child_idx;
        flat = child_flat;
    }
    if matches!(
        flat.kind,
        FlatKind::PlainScalar
            | FlatKind::StringScalar
            | FlatKind::BooleanScalar
            | FlatKind::NullScalar
            | FlatKind::IntegerScalar
            | FlatKind::FloatScalar
    ) {
        let trimmed = schemas::flat_text(flat, source).trim_matches([' ', '\t', '\r', '\n']);
        if flat.flags != NodeFlags::Multiline
            && scalar::plain_needs_folding(trimmed) == Flag::Lowered
        {
            return FactBytesMatch::Found(inspect(trimmed.as_bytes()));
        }
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::fold_plain_scalar_into(trimmed, buf);
                Ok(())
            },
            inspect,
        );
    }
    if flat.kind == FlatKind::DoubleQuoteScalar {
        let raw = schemas::flat_text(flat, source);
        let Some(body) = raw
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            return FactBytesMatch::Absent;
        };
        if flat.flags != NodeFlags::Escaped {
            return FactBytesMatch::Found(inspect(body.as_bytes()));
        }
        return with_scratch_bytes(
            scratch,
            |buf| scalar::decode_double_quoted_into(body, buf),
            inspect,
        );
    }
    if flat.kind == FlatKind::SingleQuoteScalar {
        let raw = schemas::flat_text(flat, source);
        let Some(body) = raw
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
        else {
            return FactBytesMatch::Absent;
        };
        if flat.flags != NodeFlags::Escaped {
            return FactBytesMatch::Found(inspect(body.as_bytes()));
        }
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::decode_single_quoted_into(body, buf);
                Ok(())
            },
            inspect,
        );
    }
    if flat.kind == FlatKind::BlockScalar {
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::decode_block_scalar_into(idx, flat, source, block_scalars, buf);
                Ok(())
            },
            inspect,
        );
    }
    FactBytesMatch::Absent
}

/// Zero-alloc `with_fact_bytes` fast path for YAML `StaticName`.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return FactBytesMatch::Absent;
    };
    if matches!(flat.kind, FlatKind::BlockMappingPair | FlatKind::FlowPair) {
        let FieldChild::Single(key_node) = schemas::pair_field_child(nodes, node.0, FlatField::Key)
        else {
            return FactBytesMatch::Absent;
        };
        return inspect_scalar_bytes(nodes, block_scalars, key_node.0, source, scratch, inspect);
    }
    if matches!(
        flat.kind,
        FlatKind::Anchor
            | FlatKind::AnchorName
            | FlatKind::Alias
            | FlatKind::AliasName
            | FlatKind::Tag
    ) {
        let raw = schemas::flat_text(flat, source);
        let stripped = raw
            .strip_prefix('&')
            .or_else(|| raw.strip_prefix('*'))
            .unwrap_or(raw);
        return FactBytesMatch::Found(inspect(stripped.as_bytes()));
    }
    inspect_scalar_bytes(nodes, block_scalars, node.0, source, scratch, inspect)
}

/// Zero-alloc `with_fact_bytes` fast path for YAML `StringDecoded`.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Ok((inner_idx, inner_flat)) = unwrap_value_node(nodes, node.0) else {
        return FactBytesMatch::Absent;
    };
    if !matches!(
        inner_flat.kind,
        FlatKind::DoubleQuoteScalar
            | FlatKind::SingleQuoteScalar
            | FlatKind::BlockScalar
            | FlatKind::StringScalar
            | FlatKind::PlainScalar
    ) {
        return FactBytesMatch::Absent;
    }
    inspect_scalar_bytes(nodes, block_scalars, inner_idx, source, scratch, inspect)
}

/// Static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
fn static_name(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node_idx)) else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(flat.kind, FlatKind::BlockMappingPair | FlatKind::FlowPair) {
        let FieldChild::Single(key_node) =
            schemas::pair_field_child(nodes, node_idx, FlatField::Key)
        else {
            return Err(FactMiss::Inapplicable);
        };
        return decode_scalar(nodes, block_scalars, key_node.0, source)
            .map(ScalarText::into_syntax_value);
    }
    if matches!(
        flat.kind,
        FlatKind::Anchor
            | FlatKind::AnchorName
            | FlatKind::Alias
            | FlatKind::AliasName
            | FlatKind::Tag
    ) {
        let raw = schemas::flat_text(flat, source);
        let stripped = raw
            .strip_prefix('&')
            .or_else(|| raw.strip_prefix('*'))
            .unwrap_or(raw);
        return Ok(SyntaxValue::Text(stripped.into()));
    }
    decode_scalar(nodes, block_scalars, node_idx, source).map(ScalarText::into_syntax_value)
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
        inner_flat.kind,
        FlatKind::IntegerScalar | FlatKind::FloatScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::flat_text(inner_flat, source).trim())
}

/// Decoded, raw, or escaped facts for YAML scalar strings.
fn string_fact(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (inner_idx, inner_flat) = unwrap_value_node(nodes, node_idx)?;
    if !matches!(
        inner_flat.kind,
        FlatKind::DoubleQuoteScalar
            | FlatKind::SingleQuoteScalar
            | FlatKind::BlockScalar
            | FlatKind::StringScalar
            | FlatKind::PlainScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = !matches!(inner_flat.kind, FlatKind::DoubleQuoteScalar);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let has_escape = matches!(
            inner_flat.kind,
            FlatKind::DoubleQuoteScalar | FlatKind::SingleQuoteScalar
        ) && inner_flat.flags == NodeFlags::Escaped;
        return Ok(SyntaxValue::Number(i64::from(has_escape).into()));
    }
    decode_scalar(nodes, block_scalars, inner_idx, source).map(ScalarText::into_syntax_value)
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
        inner_flat.kind,
        FlatKind::IntegerScalar | FlatKind::FloatScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(inner_flat, source).trim();
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(inner_flat.kind == FlatKind::FloatScalar).into(),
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
        if inner_flat.kind != FlatKind::IntegerScalar {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = scalar_schema::parse_yaml_int(raw)?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(inner_flat.kind, raw);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for a YAML numeric scalar.
fn numeric_order_key(kind: FlatKind, raw: &str) -> Result<SyntaxValue, FactMiss> {
    if kind == FlatKind::IntegerScalar {
        let signed = i128::from(scalar_schema::parse_yaml_int(raw)?);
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
        return Ok(SyntaxValue::Text(key.into()));
    }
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
