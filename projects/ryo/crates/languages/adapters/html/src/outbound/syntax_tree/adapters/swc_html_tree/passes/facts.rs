//! Pure node-local HTML5 static-name, namespace, decoded-string, numeric, and expression-key facts.

use super::super::constants::{DECIMAL_RADIX, HTML_WHITESPACE};
use super::super::schemas;
use super::super::types::{FactMiss, HtmlInner, HtmlNode, HtmlNumberForm, SourceText};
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
use swc_html_ast::{Attribute, Text};

/// Maximum retained capacity for the per-file `ExpressionKey` scratch buffer.
const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

/// Immutable capability contract for the HTML5 `swc_html_parser` adapter.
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

/// Resolve node-local HTML5 syntax facts directly from an `HtmlNode`.
pub(in super::super) fn node_local_fact(
    node: HtmlNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(node),
        SyntaxProperty::QualifiedName => qualified_name(node),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(node, source, bom, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(node, property),
        SyntaxProperty::ExpressionKey => expression_key(node),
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
pub(in super::super) fn static_name_str(node: HtmlNode<'_>) -> Result<&str, FactMiss> {
    match node.inner {
        HtmlInner::Document(doc) => Ok(doc.mode.as_str()),
        HtmlInner::DocumentType(doctype) => Ok(doctype.name.as_deref().unwrap_or_default()),
        HtmlInner::Element(elem) => Ok(elem.tag_name.as_ref()),
        HtmlInner::Attribute(attr) => Ok(attr.name.as_ref()),
        HtmlInner::Text(_) | HtmlInner::Comment(_) | HtmlInner::DocumentFragment(_) => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// Borrow `StringDecoded` UTF-8 bytes for HTML attributes, text, comments, and doctypes without allocation.
#[inline]
pub(in super::super) fn string_decoded_str<'a>(
    node: HtmlNode<'a>,
    source: SourceText<'a>,
    bom: Offset,
) -> Result<&'a str, FactMiss> {
    match node.inner {
        HtmlInner::Attribute(attr) => attr.value.as_deref().ok_or(FactMiss::Inapplicable),
        HtmlInner::Text(text) => Ok(text.data.as_ref()),
        HtmlInner::Comment(comment) => Ok(comment.data.as_ref()),
        HtmlInner::DocumentType(doctype) => {
            if let Some(raw) = doctype.raw.as_deref() {
                Ok(raw)
            } else {
                let span = schemas::span_to_byte_span(doctype.span, bom);
                Ok(slice_source(source, bom, span))
            }
        }
        HtmlInner::Document(_) | HtmlInner::Element(_) | HtmlInner::DocumentFragment(_) => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// Canonical HTML5 local name or document mode.
fn static_name(node: HtmlNode<'_>) -> Result<SyntaxValue, FactMiss> {
    static_name_str(node).map(|text| SyntaxValue::Text(text.into()))
}

/// Namespace-qualified HTML/SVG/MathML element name, prefixed attribute name, or doctype public ID.
fn qualified_name(node: HtmlNode<'_>) -> Result<SyntaxValue, FactMiss> {
    match node.inner {
        HtmlInner::Element(elem) => {
            let ns = schemas::namespace_short(elem.namespace);
            let mut full = String::with_capacity(ns.len() + 1_usize + elem.tag_name.len());
            full.push_str(ns);
            full.push(':');
            full.push_str(elem.tag_name.as_ref());
            Ok(SyntaxValue::Text(full.into()))
        }
        HtmlInner::Attribute(attr) => match attr.prefix.as_deref() {
            Some(prefix) if !prefix.is_empty() => {
                let mut full = String::with_capacity(prefix.len() + 1_usize + attr.name.len());
                full.push_str(prefix);
                full.push(':');
                full.push_str(attr.name.as_ref());
                Ok(SyntaxValue::Text(full.into()))
            }
            Some(_) | None => Ok(SyntaxValue::Text(attr.name.as_ref().into())),
        },
        HtmlInner::DocumentType(doctype) => doctype
            .public_id
            .as_deref()
            .map(|public_id| SyntaxValue::Text(public_id.into()))
            .ok_or(FactMiss::Inapplicable),
        HtmlInner::Document(_)
        | HtmlInner::Text(_)
        | HtmlInner::Comment(_)
        | HtmlInner::DocumentFragment(_) => Err(FactMiss::Inapplicable),
    }
}

/// Decoded, raw-quote, and entity-escape string facts for HTML attributes, text, comments, and doctypes.
fn string_fact(
    node: HtmlNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match node.inner {
        HtmlInner::Attribute(attr) => attr_string_fact(attr, property),
        HtmlInner::Text(text) => text_string_fact(text, property),
        HtmlInner::Comment(comment) => {
            if property == SyntaxProperty::StringDecoded {
                Ok(SyntaxValue::Text(comment.data.as_ref().into()))
            } else if property == SyntaxProperty::StringRaw
                || property == SyntaxProperty::StringEscaped
            {
                Ok(SyntaxValue::Number(0_i64.into()))
            } else {
                Err(FactMiss::Inapplicable)
            }
        }
        HtmlInner::DocumentType(doctype) => {
            if property == SyntaxProperty::StringDecoded {
                if let Some(raw) = doctype.raw.as_deref() {
                    Ok(SyntaxValue::Text(raw.into()))
                } else {
                    let span = schemas::span_to_byte_span(doctype.span, bom);
                    Ok(SyntaxValue::Text(slice_source(source, bom, span).into()))
                }
            } else {
                Err(FactMiss::Inapplicable)
            }
        }
        HtmlInner::Document(_) | HtmlInner::Element(_) | HtmlInner::DocumentFragment(_) => {
            Err(FactMiss::Inapplicable)
        }
    }
}

/// String facts on an HTML attribute value (`Absent` when boolean attribute has no value).
fn attr_string_fact(attr: &Attribute, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    let Some(decoded) = attr.value.as_deref() else {
        return Err(FactMiss::Inapplicable);
    };
    if property == SyntaxProperty::StringDecoded {
        Ok(SyntaxValue::Text(decoded.into()))
    } else if property == SyntaxProperty::StringRaw {
        let raw = attr.raw_value.as_deref().unwrap_or(decoded);
        let unquoted = !(raw.starts_with('"') || raw.starts_with('\''));
        Ok(SyntaxValue::Number(i64::from(unquoted).into()))
    } else if property == SyntaxProperty::StringEscaped {
        let raw = attr.raw_value.as_deref().unwrap_or(decoded);
        let inner =
            if let Some(unquoted) = raw.strip_prefix('"').and_then(|val| val.strip_suffix('"')) {
                unquoted
            } else if let Some(unquoted) = raw
                .strip_prefix('\'')
                .and_then(|val| val.strip_suffix('\''))
            {
                unquoted
            } else {
                raw
            };
        let escaped = inner.contains('&') && inner != decoded;
        Ok(SyntaxValue::Number(i64::from(escaped).into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// String facts on an HTML text node.
fn text_string_fact(text: &Text, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StringDecoded {
        Ok(SyntaxValue::Text(text.data.as_ref().into()))
    } else if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else if property == SyntaxProperty::StringEscaped {
        let raw = text.raw.as_deref().unwrap_or(text.data.as_ref());
        let escaped = raw.contains('&') && raw != text.data.as_ref();
        Ok(SyntaxValue::Number(i64::from(escaped).into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Slice `source` for `span` shifted by `bom`.
fn slice_source(source: SourceText<'_>, bom: Offset, span: ByteSpan) -> &str {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let mut result = "";
    if let Some(slice) = source.0.get(start..end) {
        result = slice;
    }
    result
}

/// Numeric literal facts on numeric HTML attribute values (e.g., `tabindex`, `colspan`, `width`).
fn numeric_fact(node: HtmlNode<'_>, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    let HtmlInner::Attribute(attr) = node.inner else {
        return Err(FactMiss::Inapplicable);
    };
    let Some(raw) = attr.value.as_deref() else {
        return Err(FactMiss::Inapplicable);
    };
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
    node: HtmlNode<'_>,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let outcome = match write_expression_key(node, &mut buf) {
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
fn write_expression_key(node: HtmlNode<'_>, shape: &mut String) -> Result<(), FactMiss> {
    match node.inner {
        HtmlInner::Attribute(attr) => {
            shape.reserve(
                attr.name.len() + 1_usize + attr.value.as_deref().map_or(0_usize, str::len),
            );
            shape.push_str(attr.name.as_ref());
            if let Some(val) = attr.value.as_deref() {
                shape.push('=');
                shape.push_str(val);
            }
            Ok(())
        }
        HtmlInner::Text(text) => {
            shape.reserve(text.data.len());
            let mut first = Flag::Raised;
            for word in text.data.split(HTML_WHITESPACE).filter(|w| !w.is_empty()) {
                if first == Flag::Lowered {
                    shape.push(' ');
                }
                shape.push_str(word);
                first = Flag::Lowered;
            }
            Ok(())
        }
        HtmlInner::Document(_)
        | HtmlInner::DocumentType(_)
        | HtmlInner::Element(_)
        | HtmlInner::Comment(_)
        | HtmlInner::DocumentFragment(_) => Err(FactMiss::Inapplicable),
    }
}

/// Position-independent canonical expression key for HTML attributes and text nodes.
fn expression_key(node: HtmlNode<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut shape = String::new();
    write_expression_key(node, &mut shape)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}
