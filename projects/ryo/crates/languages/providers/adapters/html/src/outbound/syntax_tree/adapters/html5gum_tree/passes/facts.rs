//! Pure node-local HTML5 static-name, namespace, decoded-string, numeric, and expression-key facts.

use super::super::constants::{DECIMAL_RADIX, HTML_WHITESPACE};
use super::super::schemas;
use super::super::types::{
    ArenaNode, ArenaNodeKind, FactMiss, HtmlArena, HtmlNode, HtmlNumberForm, NODE_FLAG_ESCAPED,
    NODE_FLAG_HAS_VALUE, NODE_FLAG_QUOTED, SourceText,
};
use crate::domain::fields::types::Field;
use core::cell::RefCell;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, SyntaxValue, encode_float_order, encode_i128_order,
};
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, SyntaxProperty};

/// Maximum retained capacity for the per-file `ExpressionKey` scratch buffer.
const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

/// Immutable capability contract for the HTML5 `html5gum_tree` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::ExpressionPure)
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::RangeEnd)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem)
        .without(SyntaxProperty::BindingKind)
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
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    multi_valued_fields.insert(FieldCode::from(Field::Attribute));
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

/// Resolve an [`HtmlNode`] to its borrowed [`ArenaNode`].
#[inline]
pub(in super::super) fn resolve_node(
    arena: &HtmlArena,
    node: HtmlNode,
) -> Result<&ArenaNode, FactMiss> {
    let idx = node.idx.index()?;
    arena.nodes.get(idx).ok_or(FactMiss::Inapplicable)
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
) -> Result<&'a str, FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Document => Ok(arena.mode.as_str()),
        ArenaNodeKind::DocumentType => Ok(entry
            .name
            .resolve(source.0, &arena.slab)
            .unwrap_or_default()),
        ArenaNodeKind::Element => entry.name.resolve(source.0, &arena.slab),
        ArenaNodeKind::Attribute => {
            let full = entry.name.resolve(source.0, &arena.slab)?;
            if entry.prefix_len > 0_u8 {
                let offset = usize::from(entry.prefix_len).saturating_add(1_usize);
                Ok(full.get(offset..).unwrap_or(full))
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
) -> Result<&'a str, FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Attribute => {
            if (entry.flags & NODE_FLAG_HAS_VALUE) == 0_u8 {
                return Err(FactMiss::Inapplicable);
            }
            entry.value.resolve(source.0, &arena.slab)
        }
        ArenaNodeKind::Text | ArenaNodeKind::Comment => entry.value.resolve(source.0, &arena.slab),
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
    static_name_str(arena, node, source).map(|text| SyntaxValue::Text(text.into()))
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
            let tag = entry.name.resolve(source.0, &arena.slab)?;
            let ns = schemas::namespace_short(entry.ns);
            let mut full = String::with_capacity(ns.len() + 1_usize + tag.len());
            full.push_str(ns);
            full.push(':');
            full.push_str(tag);
            Ok(SyntaxValue::Text(full.into()))
        }
        ArenaNodeKind::Attribute => {
            let full = entry.name.resolve(source.0, &arena.slab)?;
            Ok(SyntaxValue::Text(full.into()))
        }
        ArenaNodeKind::DocumentType => entry
            .value
            .resolve(source.0, &arena.slab)
            .map(|public_id| SyntaxValue::Text(public_id.into())),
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
                let data = entry.value.resolve(source.0, &arena.slab)?;
                Ok(SyntaxValue::Text(data.into()))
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
                    slice_source(source, bom, entry.span).into(),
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
    if (entry.flags & NODE_FLAG_HAS_VALUE) == 0_u8 {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringDecoded {
        let decoded = entry.value.resolve(source.0, &arena.slab)?;
        Ok(SyntaxValue::Text(decoded.into()))
    } else if property == SyntaxProperty::StringRaw {
        let unquoted = (entry.flags & NODE_FLAG_QUOTED) == 0_u8;
        Ok(SyntaxValue::Number(i64::from(unquoted).into()))
    } else if property == SyntaxProperty::StringEscaped {
        let escaped = (entry.flags & NODE_FLAG_ESCAPED) != 0_u8;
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
        let decoded = entry.value.resolve(source.0, &arena.slab)?;
        Ok(SyntaxValue::Text(decoded.into()))
    } else if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else if property == SyntaxProperty::StringEscaped {
        let escaped = (entry.flags & NODE_FLAG_ESCAPED) != 0_u8;
        Ok(SyntaxValue::Number(i64::from(escaped).into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Slice `source` for `span` shifted by `bom`.
pub(in super::super) fn slice_source(source: SourceText<'_>, bom: Offset, span: ByteSpan) -> &str {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    source.0.get(start..end).unwrap_or_default()
}

/// Numeric literal facts on numeric HTML attribute values (e.g., `tabindex`, `colspan`, `width`).
fn numeric_fact(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let entry = resolve_node(arena, node)?;
    if entry.kind != ArenaNodeKind::Attribute || (entry.flags & NODE_FLAG_HAS_VALUE) == 0_u8 {
        return Err(FactMiss::Inapplicable);
    }
    let raw = entry.value.resolve(source.0, &arena.slab)?;
    let trimmed = raw.trim_matches(HTML_WHITESPACE);
    if trimmed.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    let form = classify_number(trimmed)?;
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
        numeric_order_key(trimmed, form)
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Validate and classify an ASCII decimal number literal.
fn classify_number(trimmed: &str) -> Result<HtmlNumberForm, FactMiss> {
    let unsigned = trimmed
        .strip_prefix('+')
        .or_else(|| trimmed.strip_prefix('-'))
        .unwrap_or(trimmed);
    if unsigned.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    if unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(HtmlNumberForm::Integer);
    }
    if trimmed.parse::<f64>().is_ok_and(f64::is_finite) {
        return Ok(HtmlNumberForm::Float);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for an HTML numeric attribute value.
fn numeric_order_key(trimmed: &str, form: HtmlNumberForm) -> Result<SyntaxValue, FactMiss> {
    match form {
        HtmlNumberForm::Integer => {
            let signed = trimmed.parse::<i128>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Overflow
            })?;
            Ok(encode_i128_order(signed))
        }
        HtmlNumberForm::Float => {
            let parsed = trimmed.parse::<f64>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Inapplicable
            })?;
            Ok(encode_float_order(parsed))
        }
    }
}

/// Zero-alloc `with_fact_bytes` path for `SyntaxProperty::ExpressionKey` using a reusable scratch buffer.
pub(in super::super) fn with_expression_key_bytes<R>(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let outcome = match write_expression_key(arena, node, source, &mut buf) {
        Ok(()) => FactBytesMatch::Found(inspect(buf.as_bytes())),
        Err(_) => FactBytesMatch::Absent,
    };
    if buf.capacity() > EXPR_KEY_SCRATCH_CAP {
        buf.clear();
        buf.shrink_to(EXPR_KEY_SCRATCH_CAP);
    }
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.capacity() {
        *slot = buf;
    }
    outcome
}

/// Format the canonical expression key for an HTML attribute or text node into `shape`.
fn write_expression_key(
    arena: &HtmlArena,
    node: HtmlNode,
    source: SourceText<'_>,
    shape: &mut String,
) -> Result<(), FactMiss> {
    let entry = resolve_node(arena, node)?;
    match entry.kind {
        ArenaNodeKind::Attribute => {
            let local = static_name_str(arena, node, source)?;
            let val = if (entry.flags & NODE_FLAG_HAS_VALUE) != 0_u8 {
                entry.value.resolve(source.0, &arena.slab).ok()
            } else {
                None
            };
            shape.reserve(local.len() + 1_usize + val.map_or(0_usize, str::len));
            shape.push_str(local);
            if let Some(val_text) = val {
                shape.push('=');
                shape.push_str(val_text);
            }
            Ok(())
        }
        ArenaNodeKind::Text => {
            let data = entry.value.resolve(source.0, &arena.slab)?;
            shape.reserve(data.len());
            let mut first = Flag::Raised;
            for word in data.split(HTML_WHITESPACE).filter(|w| !w.is_empty()) {
                if first == Flag::Lowered {
                    shape.push(' ');
                }
                shape.push_str(word);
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
    let mut shape = String::new();
    write_expression_key(arena, node, source, &mut shape)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}
