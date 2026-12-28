//! Pure span conversions, node classification, and `swc_html_ast` schema mappings.

use super::types::{HtmlInner, HtmlNode, NativeTokenKind};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Flag, Offset};
use swc_common::Span;
use swc_html_ast::{Child, Namespace, Token as NativeToken};

/// Validate that the complete original source length fits in `Offset` and 1-based SWC `BytePos`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) if len < u32::MAX => Ok(Offset::from(len)),
        Ok(_) | Err(_) => Err(WalkError::Library),
    }
}

/// Raw 1-based SWC `Span` paired with the file's leading BOM offset.
pub(super) struct SwcSpanSchema {
    /// 1-based SWC byte span (or `DUMMY_SP` for synthesized tree-builder nodes).
    pub(super) span: Span,
    /// Byte length of the optional leading UTF-8 BOM.
    pub(super) bom: Offset,
}

impl From<SwcSpanSchema> for ByteSpan {
    fn from(schema: SwcSpanSchema) -> Self {
        if schema.span.is_dummy() {
            return Self {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            };
        }
        let shift = u32::from(schema.bom);
        let start = schema.span.lo.0.saturating_sub(1_u32).saturating_add(shift);
        let end = schema.span.hi.0.saturating_sub(1_u32).saturating_add(shift);
        Self {
            start: Offset::from(start),
            end: Offset::from(end.max(start)),
        }
    }
}

/// Convert an SWC 1-based `Span` into a 0-based `ByteSpan` shifted by `bom`.
///
/// Synthesized/implied HTML5 tree-builder nodes carry `DUMMY_SP` and map to `0..0`.
#[inline]
pub(super) fn span_to_byte_span(span: Span, bom: Offset) -> ByteSpan {
    ByteSpan::from(SwcSpanSchema { span, bom })
}

/// Compute `SiblingEdges` for an element at `index` inside a sequence of length `len`.
#[inline]
pub(super) const fn sibling_edges_at(index: usize, len: usize) -> SiblingEdges {
    let has_prev = index > 0_usize;
    let has_next = index.saturating_add(1_usize) < len;
    match (has_prev, has_next) {
        (false, false) => SiblingEdges::Neither,
        (false, true) => SiblingEdges::NoPrev,
        (true, false) => SiblingEdges::NoNext,
        (true, true) => SiblingEdges::Both,
    }
}

/// Resolve the AST `Node` kind of an `HtmlNode`.
#[inline]
pub(super) const fn node_kind(node: HtmlNode<'_>) -> Node {
    match node.inner {
        HtmlInner::Document(_) => Node::Document,
        HtmlInner::DocumentType(_) => Node::DocumentType,
        HtmlInner::Element(_) => Node::Element,
        HtmlInner::Attribute(_) => Node::Attribute,
        HtmlInner::Text(_) => Node::Text,
        HtmlInner::Comment(_) => Node::Comment,
        HtmlInner::DocumentFragment(_) => Node::DocumentFragment,
    }
}

/// Whether `node` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn is_leaf(node: HtmlNode<'_>) -> Flag {
    match node.inner {
        HtmlInner::DocumentType(_)
        | HtmlInner::Attribute(_)
        | HtmlInner::Text(_)
        | HtmlInner::Comment(_) => Flag::Raised,
        HtmlInner::Document(_) | HtmlInner::Element(_) | HtmlInner::DocumentFragment(_) => {
            Flag::Lowered
        }
    }
}

/// Half-open UTF-8 byte span of `node` in original file coordinates.
#[inline]
pub(super) fn node_span(node: HtmlNode<'_>, bom: Offset, source_len: Offset) -> ByteSpan {
    match node.inner {
        HtmlInner::Document(_) => ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        },
        HtmlInner::DocumentType(doctype) => span_to_byte_span(doctype.span, bom),
        HtmlInner::Element(elem) => span_to_byte_span(elem.span, bom),
        HtmlInner::Attribute(attr) => span_to_byte_span(attr.span, bom),
        HtmlInner::Text(text) => span_to_byte_span(text.span, bom),
        HtmlInner::Comment(comment) => span_to_byte_span(comment.span, bom),
        HtmlInner::DocumentFragment(frag) => span_to_byte_span(frag.span, bom),
    }
}

/// Convert a borrowed `swc_html_ast::Child` into `HtmlInner`.
#[inline]
pub(super) const fn child_inner(child: &Child) -> HtmlInner<'_> {
    match child {
        Child::DocumentType(doctype) => HtmlInner::DocumentType(doctype),
        Child::Element(elem) => HtmlInner::Element(elem),
        Child::Text(text) => HtmlInner::Text(text),
        Child::Comment(comment) => HtmlInner::Comment(comment),
    }
}

/// Map an `swc_html_ast::Token` to its lexical `Token` kind, skipping `Eof`.
#[inline]
pub(super) const fn native_token_kind(token: &NativeToken) -> NativeTokenKind {
    match token {
        NativeToken::Doctype { .. } => NativeTokenKind::Token(Token::Doctype),
        NativeToken::StartTag { .. } => NativeTokenKind::Token(Token::StartTag),
        NativeToken::EndTag { .. } => NativeTokenKind::Token(Token::EndTag),
        NativeToken::Comment { .. } => NativeTokenKind::Token(Token::Comment),
        NativeToken::Character { .. } => NativeTokenKind::Token(Token::Characters),
        NativeToken::Eof => NativeTokenKind::Eof,
    }
}

/// Canonical short namespace prefix for an HTML5/SVG/MathML namespace.
#[inline]
pub(super) const fn namespace_short(ns: Namespace) -> &'static str {
    match ns {
        Namespace::HTML => "html",
        Namespace::MATHML => "mathml",
        Namespace::SVG => "svg",
        Namespace::XLINK => "xlink",
        Namespace::XML => "xml",
        Namespace::XMLNS => "xmlns",
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
