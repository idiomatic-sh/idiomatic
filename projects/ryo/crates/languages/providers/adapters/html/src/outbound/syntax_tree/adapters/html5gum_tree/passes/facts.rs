//! Pure node-local HTML5 static-name, namespace, decoded-string, numeric, and expression-key facts.

use super::super::constants::{
    DECIMAL_RADIX, EMPTY_TEXT, HTML_WHITESPACE, NODE_FLAG_ESCAPED, NODE_FLAG_HAS_VALUE,
    NODE_FLAG_QUOTED, RETAIN_SCRATCH_CAP,
};
use super::super::schemas;
use super::super::types::{
    ArenaNode, ArenaNodeKind, FactMiss, HtmlArena, HtmlNode, HtmlNumberForm, HtmlSlice,
    HtmlTextBuffer, SourceText,
};
use super::arena_ops;
use crate::domain::fields::types::Field;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatOrderValue, SignedIntOrder, SyntaxValue,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, SyntaxProperty};

/// Borrowed fast-path text result for `with_fact_bytes`.
pub(in super::super) enum FastFactText<'ast> {
    /// Zero-copy slice for the requested property.
    Found(HtmlSlice<'ast>),
    /// Property is supported by this fast path and absent on this node.
    Absent,
    /// Delegate to `ExpressionKey` or general `fact()`.
    Delegate,
}

/// Dispatch zero-copy `StaticName` and `StringDecoded` lookups for `with_fact_bytes`.
#[inline]
pub(in super::super) fn fast_fact_text<'ast>(
    arena: &'ast HtmlArena,
    node: HtmlNode,
    source: SourceText<'ast>,
    bom: Offset,
    property: SyntaxProperty,
) -> FastFactText<'ast> {
    let res = if property == SyntaxProperty::StaticName {
        static_name_str(arena, node, source)
    } else if property == SyntaxProperty::StringDecoded {
        string_decoded_str(arena, node, source, bom)
    } else {
        return FastFactText::Delegate;
    };
    match res {
        Ok(text) => FastFactText::Found(text),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => FastFactText::Absent,
    }
}

/// Cap and restore an expression-key scratch buffer into `slot` when larger.
#[inline]
pub(in super::super) fn restore_expr_key_scratch(
    mut buf: HtmlTextBuffer,
    slot: &mut HtmlTextBuffer,
) {
    buf.0.clear();
    if buf.0.capacity() > RETAIN_SCRATCH_CAP {
        buf.0.shrink_to(RETAIN_SCRATCH_CAP);
    }
    if buf.0.capacity() >= slot.0.capacity() {
        *slot = buf;
    }
}

/// Classification of `SyntaxProperty` dispatch in the HTML5 adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum HtmlPropertyGroup {
    /// Handled by `node_local_fact`.
    Local,
    /// Handled by document-scoped HTML5 `id` binding resolution.
    Binding,
    /// Unsupported by this adapter (`WalkError::Unsupported`).
    Unsupported,
}

/// Classify `property` into local, binding, or unsupported dispatch.
#[inline]
pub(in super::super) const fn classify_property(property: SyntaxProperty) -> HtmlPropertyGroup {
    if matches!(
        property,
        SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ExpressionKey
    ) {
        HtmlPropertyGroup::Local
    } else if matches!(
        property,
        SyntaxProperty::BindingId
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
    ) {
        HtmlPropertyGroup::Binding
    } else {
        HtmlPropertyGroup::Unsupported
    }
}

/// Immutable capability contract for the HTML5 `html5gum_tree` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        - SyntaxProperty::ExpressionPure
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
        - SyntaxProperty::RangeStart
        - SyntaxProperty::RangeEnd
        - SyntaxProperty::DecorationTarget
        - SyntaxProperty::DecorationArguments
        - SyntaxProperty::DecorationItem
        - SyntaxProperty::BindingKind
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
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    multi_valued_fields |= FieldCode::from(Field::Attribute);
    ProviderCapabilities {
        supported_properties,
        token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::BackslashAndAmpersand,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Resolve an `HtmlNode` to its borrowed `ArenaNode`.
#[inline]
pub(in super::super) fn resolve_node(
    arena: &HtmlArena,
    node: HtmlNode,
) -> Result<&ArenaNode, FactMiss> {
    let idx = arena_ops::node_index(node.idx)?;
    arena.nodes.get(idx.0).ok_or(FactMiss::Inapplicable)
}

/// Resolve node-local HTML5 syntax facts directly from an `HtmlNode`.
pub(in super::super) fn node_local_fact(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(arena, node, source),
        SyntaxProperty::QualifiedName => qualified_name(arena, node, source),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(arena, node, source, bom, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(arena, node, source, property),
        SyntaxProperty::ExpressionKey => expression_key(arena, node, source),
        SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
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

/// Borrow canonical HTML5 `StaticName` UTF-8 bytes without heap allocation.
#[inline]
pub(in super::super) fn static_name_str<'a>(
    arena: &'a HtmlArena,
    node: HtmlNode,
    source: SourceText<'a>,
) -> Result<HtmlSlice<'a>, FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Document => Ok(arena_ops::quirks_kind_str(arena.mode)),
        ArenaNodeKind::DocumentType => {
            match arena_ops::resolve_text(entry.name, source, &arena.slab) {
                Ok(text) => Ok(text),
                Err(_) => Ok(HtmlSlice(EMPTY_TEXT)),
            }
        }
        ArenaNodeKind::Element => arena_ops::resolve_text(entry.name, source, &arena.slab),
        ArenaNodeKind::Attribute => {
            let full = arena_ops::resolve_text(entry.name, source, &arena.slab)?;
            if entry.prefix_len.0 > 0_u8 {
                let offset = usize::from(entry.prefix_len.0).saturating_add(1_usize);
                if let Some(local) = full.0.get(offset..) {
                    Ok(HtmlSlice(local))
                } else {
                    Ok(full)
                }
            } else {
                Ok(full)
            }
        }
        ArenaNodeKind::Text | ArenaNodeKind::Comment | ArenaNodeKind::DocumentFragment => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// Borrow `StringDecoded` UTF-8 bytes for HTML attributes, text, comments, and doctypes without allocation.
#[inline]
pub(in super::super) fn string_decoded_str<'a>(
    arena: &'a HtmlArena,
    node: HtmlNode,
    source: SourceText<'a>,
    bom: Offset,
) -> Result<HtmlSlice<'a>, FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Attribute => {
            if (entry.flags.0 & NODE_FLAG_HAS_VALUE) == 0_u8 {
                return Err(FactMiss::Inapplicable);
            }
            arena_ops::resolve_text(entry.value, source, &arena.slab)
        }
        ArenaNodeKind::Text | ArenaNodeKind::Comment => {
            arena_ops::resolve_text(entry.value, source, &arena.slab)
        }
        ArenaNodeKind::DocumentType => Ok(slice_source(source, bom, entry.span)),
        ArenaNodeKind::Document | ArenaNodeKind::Element | ArenaNodeKind::DocumentFragment => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// Canonical HTML5 local name or document mode.
fn static_name(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    static_name_str(arena, node, source).map(|text| SyntaxValue::Text(text.0.into()))
}

/// Namespace-qualified HTML/SVG/MathML element name, prefixed attribute name, or doctype public ID.
fn qualified_name(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Element => {
            let tag = arena_ops::resolve_text(entry.name, source, &arena.slab)?;
            let ns = schemas::namespace_short(entry.ns);
            let mut full = String::with_capacity(ns.len() + 1_usize + tag.0.len());
            full.push_str(ns);
            full.push(':');
            full.push_str(tag.0);
            Ok(SyntaxValue::Text(full.into()))
        }
        ArenaNodeKind::Attribute => {
            let full = arena_ops::resolve_text(entry.name, source, &arena.slab)?;
            Ok(SyntaxValue::Text(full.0.into()))
        }
        ArenaNodeKind::DocumentType => arena_ops::resolve_text(entry.value, source, &arena.slab)
            .map(|public_id| SyntaxValue::Text(public_id.0.into())),
        ArenaNodeKind::Document
        | ArenaNodeKind::Text
        | ArenaNodeKind::Comment
        | ArenaNodeKind::DocumentFragment => Err(FactMiss::Inapplicable),
    }
}

/// Decoded, raw-quote, and entity-escape string facts for HTML attributes, text, comments, and doctypes.
fn string_fact(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Attribute => attr_string_fact(arena, entry, source, property),
        ArenaNodeKind::Text => text_string_fact(arena, entry, source, property),
        ArenaNodeKind::Comment => {
            if property == SyntaxProperty::StringDecoded {
                let data = arena_ops::resolve_text(entry.value, source, &arena.slab)?;
                Ok(SyntaxValue::Text(data.0.into()))
            } else if property == SyntaxProperty::StringRaw
                || property == SyntaxProperty::StringEscaped
            {
                Ok(SyntaxValue::Number(0_i64.into()))
            } else {
                Err(FactMiss::Inapplicable)
            }
        }
        ArenaNodeKind::DocumentType => {
            if property == SyntaxProperty::StringDecoded {
                Ok(SyntaxValue::Text(
                    slice_source(source, bom, entry.span).0.into(),
                ))
            } else {
                Err(FactMiss::Inapplicable)
            }
        }
        ArenaNodeKind::Document | ArenaNodeKind::Element | ArenaNodeKind::DocumentFragment => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// String facts on an HTML attribute value (`Absent` when boolean attribute has no value).
fn attr_string_fact(
    arena: &HtmlArena,
    entry: &ArenaNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if (entry.flags.0 & NODE_FLAG_HAS_VALUE) == 0_u8 {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringDecoded {
        let decoded = arena_ops::resolve_text(entry.value, source, &arena.slab)?;
        Ok(SyntaxValue::Text(decoded.0.into()))
    } else if property == SyntaxProperty::StringRaw {
        let unquoted = (entry.flags.0 & NODE_FLAG_QUOTED) == 0_u8;
        Ok(SyntaxValue::Number(i64::from(unquoted).into()))
    } else if property == SyntaxProperty::StringEscaped {
        let escaped = (entry.flags.0 & NODE_FLAG_ESCAPED) != 0_u8;
        Ok(SyntaxValue::Number(i64::from(escaped).into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// String facts on an HTML text node.
fn text_string_fact(
    arena: &HtmlArena,
    entry: &ArenaNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StringDecoded {
        let decoded = arena_ops::resolve_text(entry.value, source, &arena.slab)?;
        Ok(SyntaxValue::Text(decoded.0.into()))
    } else if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else if property == SyntaxProperty::StringEscaped {
        let escaped = (entry.flags.0 & NODE_FLAG_ESCAPED) != 0_u8;
        Ok(SyntaxValue::Number(i64::from(escaped).into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Slice `source` for `span` shifted by `bom`.
pub(in super::super) fn slice_source(
    source: SourceText<'_>,
    bom: Offset,
    span: ByteSpan,
) -> HtmlSlice<'_> {
    let shift = schemas::u32_to_usize(u32::from(bom));
    let start = schemas::u32_to_usize(u32::from(span.start)).saturating_sub(shift);
    let end = schemas::u32_to_usize(u32::from(span.end)).saturating_sub(shift);
    if let Some(slice) = source.0.get(start..end) {
        HtmlSlice(slice)
    } else {
        HtmlSlice(EMPTY_TEXT)
    }
}

/// Numeric literal facts on numeric HTML attribute values (e.g., `tabindex`, `colspan`, `width`).
fn numeric_fact(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let entry = resolve_node(arena, node)?;
    if entry.kind != ArenaNodeKind::Attribute || (entry.flags.0 & NODE_FLAG_HAS_VALUE) == 0_u8 {
        return Err(FactMiss::Inapplicable);
    }
    let raw = arena_ops::resolve_text(entry.value, source, &arena.slab)?;
    let trimmed = raw.0.trim_matches(HTML_WHITESPACE);
    if trimmed.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    let form = classify_number(HtmlSlice(trimmed))?;
    if property == SyntaxProperty::NumericRadix {
        Ok(SyntaxValue::Number(DECIMAL_RADIX.into()))
    } else if property == SyntaxProperty::NumericDigits {
        Ok(SyntaxValue::Text(trimmed.into()))
    } else if property == SyntaxProperty::NumericFloat {
        Ok(SyntaxValue::Number(
            i64::from(form == HtmlNumberForm::Float).into(),
        ))
    } else if property == SyntaxProperty::NumericValue {
        if form != HtmlNumberForm::Integer {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = trimmed.parse::<i64>().map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        })?;
        Ok(SyntaxValue::Number(parsed.into()))
    } else if property == SyntaxProperty::NumericOrder {
        numeric_order_key(HtmlSlice(trimmed), form)
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Validate and classify an ASCII decimal number literal.
fn classify_number(trimmed: HtmlSlice<'_>) -> Result<HtmlNumberForm, FactMiss> {
    let unsigned = trimmed
        .0
        .strip_prefix('+')
        .or_else(|| trimmed.0.strip_prefix('-'))
        .unwrap_or(trimmed.0);
    if unsigned.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    if unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(HtmlNumberForm::Integer);
    }
    if trimmed.0.parse::<f64>().is_ok_and(f64::is_finite) {
        return Ok(HtmlNumberForm::Float);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for an HTML numeric attribute value.
fn numeric_order_key(
    trimmed: HtmlSlice<'_>,
    form: HtmlNumberForm,
) -> Result<SyntaxValue, FactMiss> {
    match form {
        HtmlNumberForm::Integer => {
            let signed = trimmed.0.parse::<i128>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Overflow
            })?;
            Ok(SyntaxValue::from(SignedIntOrder(signed)))
        }
        HtmlNumberForm::Float => {
            let parsed = trimmed.0.parse::<f64>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Inapplicable
            })?;
            Ok(SyntaxValue::from(FloatOrderValue(parsed)))
        }
    }
}

/// Format the canonical expression key for an HTML attribute or text node into `shape`.
pub(in super::super) fn write_expression_key(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    shape: &mut HtmlTextBuffer,
) -> Result<(), FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Attribute => {
            let local = static_name_str(arena, node, source)?;
            if (entry.flags.0 & NODE_FLAG_HAS_VALUE) != 0_u8
                && let Ok(val_text) = arena_ops::resolve_text(entry.value, source, &arena.slab)
            {
                shape.0.reserve(local.0.len() + 1_usize + val_text.0.len());
                shape.0.push_str(local.0);
                shape.0.push('=');
                shape.0.push_str(val_text.0);
            } else {
                shape.0.reserve(local.0.len());
                shape.0.push_str(local.0);
            }
            Ok(())
        }
        ArenaNodeKind::Text => {
            let data = arena_ops::resolve_text(entry.value, source, &arena.slab)?;
            shape.0.reserve(data.0.len());
            let mut first = Flag::Raised;
            for word in data.0.split(HTML_WHITESPACE).filter(|w| !w.is_empty()) {
                if first == Flag::Lowered {
                    shape.0.push(' ');
                }
                shape.0.push_str(word);
                first = Flag::Lowered;
            }
            Ok(())
        }
        ArenaNodeKind::Document
        | ArenaNodeKind::DocumentType
        | ArenaNodeKind::Element
        | ArenaNodeKind::Comment
        | ArenaNodeKind::DocumentFragment => Err(FactMiss::Inapplicable),
    }
}

/// Position-independent canonical expression key for HTML attributes and text nodes.
fn expression_key(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut shape = HtmlTextBuffer(String::new());
    write_expression_key(arena, node, source, &mut shape)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.0.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}
