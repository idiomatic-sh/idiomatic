//! Pure YAML 1.2 scalar decoding, static-name, and numeric language facts over flat nodes.

use super::super::constants::{
    AMPERSAND_BYTES, DOUBLE_QUOTE_BYTES, FACT_SCRATCH_RETAIN_BYTES, HEX_PREFIX, OCT_PREFIX,
    SINGLE_QUOTE_BYTES, STAR_BYTES,
};
use super::super::schemas;
use super::super::types::{
    ChildHit, FactMiss, FlagBits, ResolvedNode, SourceText, SpanError, YamlBytes, YamlNode,
    YamlSlice, YamlTextBuffer,
};
use super::{scalar, scalar_schema};
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatOrderValue, SignedIntOrder, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_parser::FlatNode;
use ryo_parser_yaml::{YamlBlockScalarInfo, YamlField, YamlNodeKind};

/// Immutable capability contract for the flat-preorder YAML 1.2 adapter.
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
        escape_introducers: EscapeIntroducers::HexUnicodeOrLineJoin,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Resolve node-local YAML syntax facts directly from a flat `YamlNode` (excluding `ExpressionKey` and `QualifiedName`).
pub(in super::super) fn node_local_fact(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StaticName {
        static_name(nodes, node_flag_bits, block_scalars, node, source)
    } else if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringRaw | SyntaxProperty::StringEscaped
    ) {
        string_fact(nodes, node_flag_bits, block_scalars, node, source, property)
    } else if matches!(
        property,
        SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
    ) {
        numeric_fact(nodes, node, source, property)
    } else if property == SyntaxProperty::ExpressionPure {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Cohesive resolver materializing decoded YAML scalar bytes into reusable caller scratch or borrowing zero-copy.
struct ScalarBytesResolver<'a, 's> {
    /// Flat preorder YAML AST nodes.
    nodes: &'a [FlatNode<YamlNodeKind, YamlField>],
    /// Dense 1-bit-per-node auxiliary flag bitset.
    node_flag_bits: FlagBits<'a>,
    /// Precomputed block-scalar metadata side table.
    block_scalars: &'a [YamlBlockScalarInfo],
    /// Borrowed UTF-8 YAML source text.
    source: SourceText<'s>,
    /// Caller-managed reusable decode buffer.
    scratch: &'s mut YamlTextBuffer,
}

impl<'s> ScalarBytesResolver<'_, 's> {
    /// Decode or borrow a YAML double- or single-quoted scalar node's UTF-8 bytes.
    #[inline]
    fn resolve_quoted(
        self,
        flat: FlatNode<YamlNodeKind, YamlField>,
        node: YamlNode,
    ) -> Result<YamlBytes<'s>, FactMiss> {
        let is_double = flat.kind() == YamlNodeKind::DoubleQuoteScalar;
        let quote_bytes = if is_double {
            DOUBLE_QUOTE_BYTES
        } else {
            SINGLE_QUOTE_BYTES
        };
        if schemas::node_has_flag(self.node_flag_bits, node) == Flag::Lowered {
            let raw = schemas::flat_bytes(flat, self.source)
                .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
            let body = raw
                .0
                .strip_prefix(quote_bytes)
                .and_then(|rest| rest.strip_suffix(quote_bytes))
                .ok_or(FactMiss::Inapplicable)?;
            return Ok(YamlBytes(body));
        }
        let raw = schemas::flat_text(flat, self.source)
            .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
        let quote_char = if is_double { '"' } else { '\'' };
        let body = raw
            .0
            .strip_prefix(quote_char)
            .and_then(|rest| rest.strip_suffix(quote_char))
            .ok_or(FactMiss::Inapplicable)?;
        self.scratch.0.clear();
        self.scratch.0.shrink_to(FACT_SCRATCH_RETAIN_BYTES);
        if is_double {
            scalar::decode_double_quoted_into(YamlSlice(body), self.scratch)?;
        } else {
            scalar::decode_single_quoted_into(YamlSlice(body), self.scratch);
        }
        Ok(YamlBytes(self.scratch.0.as_bytes()))
    }

    /// Resolve a YAML scalar node's decoded UTF-8 bytes directly into a borrowed or scratch slice.
    #[inline]
    fn resolve_scalar(self, mut node: YamlNode) -> Result<YamlBytes<'s>, FactMiss> {
        let Some(&first) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return Err(FactMiss::Invariant);
        };
        let mut flat = first;
        while matches!(
            flat.kind(),
            YamlNodeKind::BlockValue | YamlNodeKind::FlowValue
        ) {
            let ChildHit::Found {
                node: child_node, ..
            } = schemas::first_value_child(self.nodes, node)
            else {
                return Err(FactMiss::Inapplicable);
            };
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child_node.0)) else {
                return Err(FactMiss::Invariant);
            };
            node = child_node;
            flat = child_flat;
        }
        if matches!(
            flat.kind(),
            YamlNodeKind::BooleanScalar
                | YamlNodeKind::NullScalar
                | YamlNodeKind::IntegerScalar
                | YamlNodeKind::FloatScalar
        ) {
            let raw = schemas::flat_bytes(flat, self.source)
                .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
            return Ok(scalar::trim_ascii_yaml_ws(raw));
        }
        if matches!(
            flat.kind(),
            YamlNodeKind::PlainScalar | YamlNodeKind::StringScalar
        ) {
            if schemas::node_has_flag(self.node_flag_bits, node) == Flag::Lowered {
                let raw = schemas::flat_bytes(flat, self.source)
                    .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
                return Ok(scalar::trim_ascii_yaml_ws(raw));
            }
            let raw = schemas::flat_text(flat, self.source)
                .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
            let trimmed = scalar::trim_ascii_yaml_ws_str(raw);
            self.scratch.0.clear();
            self.scratch.0.shrink_to(FACT_SCRATCH_RETAIN_BYTES);
            scalar::fold_plain_scalar_into(trimmed, self.scratch);
            return Ok(YamlBytes(self.scratch.0.as_bytes()));
        }
        if matches!(
            flat.kind(),
            YamlNodeKind::DoubleQuoteScalar | YamlNodeKind::SingleQuoteScalar
        ) {
            return self.resolve_quoted(flat, node);
        }
        if flat.kind() == YamlNodeKind::BlockScalar {
            self.scratch.0.clear();
            self.scratch.0.shrink_to(FACT_SCRATCH_RETAIN_BYTES);
            scalar::decode_block_scalar_into(
                node,
                flat,
                self.source,
                self.block_scalars,
                self.scratch,
            )?;
            return Ok(YamlBytes(self.scratch.0.as_bytes()));
        }
        Err(FactMiss::Inapplicable)
    }
}

/// Zero-alloc fast path resolving YAML `StaticName` UTF-8 bytes into source or caller scratch.
#[inline]
pub(in super::super) fn resolve_static_name_bytes<'s>(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'s>,
    scratch: &'s mut YamlTextBuffer,
) -> Result<YamlBytes<'s>, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Invariant);
    };
    if matches!(
        flat.kind(),
        YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
    ) {
        let FieldChild::Single(key_node) = schemas::pair_field_child(nodes, node, YamlField::Key)
        else {
            return Err(FactMiss::Inapplicable);
        };
        return ScalarBytesResolver {
            nodes,
            node_flag_bits,
            block_scalars,
            source,
            scratch,
        }
        .resolve_scalar(key_node);
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Alias
            | YamlNodeKind::AliasName
            | YamlNodeKind::Tag
    ) {
        let raw = schemas::flat_bytes(flat, source)
            .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
        let stripped = raw
            .0
            .strip_prefix(AMPERSAND_BYTES)
            .or_else(|| raw.0.strip_prefix(STAR_BYTES))
            .unwrap_or(raw.0);
        return Ok(YamlBytes(stripped));
    }
    ScalarBytesResolver {
        nodes,
        node_flag_bits,
        block_scalars,
        source,
        scratch,
    }
    .resolve_scalar(node)
}

/// Zero-alloc fast path resolving YAML `StringDecoded` UTF-8 bytes into source or caller scratch.
#[inline]
pub(in super::super) fn resolve_string_decoded_bytes<'s>(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'s>,
    scratch: &'s mut YamlTextBuffer,
) -> Result<YamlBytes<'s>, FactMiss> {
    let ResolvedNode {
        node: inner_node,
        flat: inner_flat,
    } = scalar::unwrap_value_node(nodes, node)?;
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
    ScalarBytesResolver {
        nodes,
        node_flag_bits,
        block_scalars,
        source,
        scratch,
    }
    .resolve_scalar(inner_node)
}

/// Static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
fn static_name(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(FactMiss::Invariant);
    };
    if matches!(
        flat.kind(),
        YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
    ) {
        let FieldChild::Single(key_node) = schemas::pair_field_child(nodes, node, YamlField::Key)
        else {
            return Err(FactMiss::Inapplicable);
        };
        return scalar::decode_scalar(nodes, node_flag_bits, block_scalars, key_node, source)
            .map(SyntaxValue::from);
    }
    if matches!(
        flat.kind(),
        YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Alias
            | YamlNodeKind::AliasName
            | YamlNodeKind::Tag
    ) {
        let raw = schemas::flat_text(flat, source)
            .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
        let stripped = raw
            .0
            .strip_prefix('&')
            .or_else(|| raw.0.strip_prefix('*'))
            .unwrap_or(raw.0);
        return Ok(SyntaxValue::Text(stripped.into()));
    }
    scalar::decode_scalar(nodes, node_flag_bits, block_scalars, node, source).map(SyntaxValue::from)
}

/// Borrow trimmed numeric digits for zero-copy `NumericDigits` queries.
#[inline]
pub(in super::super) fn numeric_digits_slice<'a>(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node: YamlNode,
    source: SourceText<'a>,
) -> Result<YamlSlice<'a>, FactMiss> {
    let ResolvedNode {
        flat: inner_flat, ..
    } = scalar::unwrap_value_node(nodes, node)?;
    if !matches!(
        inner_flat.kind(),
        YamlNodeKind::IntegerScalar | YamlNodeKind::FloatScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(inner_flat, source)
        .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
    Ok(scalar::trim_ascii_yaml_ws_str(raw))
}

/// Decoded, raw, or escaped facts for YAML scalar strings.
fn string_fact(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let ResolvedNode {
        node: inner_node,
        flat: inner_flat,
    } = scalar::unwrap_value_node(nodes, node)?;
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
        ) && u32::from(inner_flat.subtree_end())
            > inner_node.0.saturating_add(1_u32);
        return Ok(SyntaxValue::Number(i64::from(has_escape).into()));
    }
    scalar::decode_scalar(nodes, node_flag_bits, block_scalars, inner_node, source)
        .map(SyntaxValue::from)
}

/// Numeric literal facts for YAML 1.2 integer and float scalars.
fn numeric_fact(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node: YamlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let ResolvedNode {
        flat: inner_flat, ..
    } = scalar::unwrap_value_node(nodes, node)?;
    if !matches!(
        inner_flat.kind(),
        YamlNodeKind::IntegerScalar | YamlNodeKind::FloatScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = YamlSlice(
        schemas::flat_text(inner_flat, source)
            .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?
            .0
            .trim(),
    );
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(inner_flat.kind() == YamlNodeKind::FloatScalar).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.0.starts_with(HEX_PREFIX) {
            16_i64
        } else if raw.0.starts_with(OCT_PREFIX) {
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
        return Ok(SyntaxValue::Number(parsed.0.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(inner_flat.kind(), raw);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for a YAML numeric scalar.
fn numeric_order_key(kind: YamlNodeKind, raw: YamlSlice<'_>) -> Result<SyntaxValue, FactMiss> {
    if kind == YamlNodeKind::IntegerScalar {
        let signed = i128::from(scalar_schema::parse_yaml_int(raw)?.0);
        return Ok(SyntaxValue::from(SignedIntOrder(signed)));
    }
    let parsed = raw.0.parse::<f64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Inapplicable
    })?;
    Ok(SyntaxValue::from(FloatOrderValue(parsed)))
}

/// Whether `property` is handled by the YAML 1.2 adapter (`Flag::Lowered` returns `WalkError::Unsupported`).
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

/// Append all direct AST children of `node` in source order into `out`.
pub(in super::super) fn push_children(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node: YamlNode,
    out: &mut Vec<YamlNode>,
) {
    let flat = schemas::require_node(nodes, node);
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    while child < end {
        out.push(YamlNode(child));
        child = u32::from(schemas::require_node(nodes, YamlNode(child)).subtree_end());
    }
}
