//! Pure span conversions, node classification, and HTML5 schema tables for `html5gum_tree`.

use super::types::{ArenaNode, ArenaNodeKind, DocumentMode, HtmlNamespace};
use crate::domain::nodes::types::Node;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Flag, Offset};

/// Validate that the complete original source length fits in `Offset` and 31-bit `TextRef` spans.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) if len < (1_u32 << 31_u32) => Ok(Offset::from(len)),
        Ok(_) | Err(_) => Err(WalkError::Library),
    }
}

/// Convert local 0-based byte bounds (after BOM) into an original-file [`ByteSpan`].
#[inline]
pub(super) fn offset_span(start: usize, end: usize, bom: Offset) -> ByteSpan {
    let shift = u32::from(bom);
    let lo = u32::try_from(start)
        .unwrap_or(u32::MAX)
        .saturating_add(shift);
    let hi = u32::try_from(end)
        .unwrap_or(u32::MAX)
        .saturating_add(shift)
        .max(lo);
    ByteSpan {
        start: Offset::from(lo),
        end: Offset::from(hi),
    }
}

/// Compute [`SiblingEdges`] for an element at `index` inside a sequence of length `len`.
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

/// Resolve the AST [`Node`] kind of an [`ArenaNodeKind`].
#[inline]
pub(super) const fn node_kind(kind: ArenaNodeKind) -> Node {
    match kind {
        ArenaNodeKind::Document => Node::Document,
        ArenaNodeKind::DocumentType => Node::DocumentType,
        ArenaNodeKind::Element => Node::Element,
        ArenaNodeKind::Attribute => Node::Attribute,
        ArenaNodeKind::Text => Node::Text,
        ArenaNodeKind::Comment => Node::Comment,
        ArenaNodeKind::DocumentFragment => Node::DocumentFragment,
    }
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn is_leaf(kind: ArenaNodeKind) -> Flag {
    match kind {
        ArenaNodeKind::DocumentType
        | ArenaNodeKind::Attribute
        | ArenaNodeKind::Text
        | ArenaNodeKind::Comment => Flag::Raised,
        ArenaNodeKind::Document | ArenaNodeKind::Element | ArenaNodeKind::DocumentFragment => {
            Flag::Lowered
        }
    }
}

/// Half-open UTF-8 byte span of an [`ArenaNode`] in original file coordinates.
#[inline]
pub(super) const fn node_span(node: &ArenaNode, source_len: Offset) -> ByteSpan {
    match node.kind {
        ArenaNodeKind::Document => ByteSpan {
            start: Offset(0_u32),
            end: source_len,
        },
        ArenaNodeKind::DocumentType
        | ArenaNodeKind::Element
        | ArenaNodeKind::Attribute
        | ArenaNodeKind::Text
        | ArenaNodeKind::Comment
        | ArenaNodeKind::DocumentFragment => node.span,
    }
}

/// Canonical short namespace prefix for an HTML5, SVG, or `MathML` namespace.
#[inline]
pub(super) const fn namespace_short(ns: HtmlNamespace) -> &'static str {
    match ns {
        HtmlNamespace::Html => "html",
        HtmlNamespace::MathMl => "mathml",
        HtmlNamespace::Svg => "svg",
        HtmlNamespace::Xlink => "xlink",
        HtmlNamespace::Xml => "xml",
        HtmlNamespace::Xmlns => "xmlns",
    }
}

/// Whether an HTML tag name is a void element that never takes a closing tag.
#[inline]
pub(super) fn is_void_element(tag: &str) -> Flag {
    let matched = matches!(
        tag,
        "area"
            | "base"
            | "basefont"
            | "bgsound"
            | "br"
            | "col"
            | "embed"
            | "frame"
            | "hr"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    );
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Whether an HTML tag name belongs to document `<head>` metadata before `<body>`.
#[inline]
pub(super) fn is_head_element(tag: &str) -> Flag {
    let matched = matches!(
        tag,
        "base"
            | "basefont"
            | "bgsound"
            | "link"
            | "meta"
            | "noframes"
            | "noscript"
            | "script"
            | "style"
            | "template"
            | "title"
    );
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Whether opening `tag` implicitly closes an open `<p>` element in HTML5.
#[inline]
pub(super) fn closes_open_p(tag: &str) -> Flag {
    let matched = matches!(
        tag,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "details"
            | "dialog"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "hr"
            | "li"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "search"
            | "section"
            | "table"
            | "ul"
    );
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Resolve HTML5 document quirks mode from a parsed `<!DOCTYPE ...>` declaration.
pub(super) fn resolve_doctype_mode(
    name: &str,
    public_id: Option<&str>,
    system_id: Option<&str>,
    force_quirks: Flag,
) -> DocumentMode {
    if force_quirks == Flag::Raised || !name.eq_ignore_ascii_case("html") {
        return DocumentMode::Quirks;
    }
    let Some(pub_id) = public_id else {
        return DocumentMode::NoQuirks;
    };
    let upper = pub_id.to_ascii_uppercase();
    if upper.starts_with("-//W3C//DTD XHTML 1.0 FRAMESET//")
        || upper.starts_with("-//W3C//DTD XHTML 1.0 TRANSITIONAL//")
    {
        return DocumentMode::LimitedQuirks;
    }
    if upper.starts_with("-//W3C//DTD HTML 4.01 FRAMESET//")
        || upper.starts_with("-//W3C//DTD HTML 4.01 TRANSITIONAL//")
    {
        return if system_id.is_some() {
            DocumentMode::LimitedQuirks
        } else {
            DocumentMode::Quirks
        };
    }
    if upper.starts_with("-//W3C//DTD HTML 4.0 ")
        || upper.starts_with("-//W3C//DTD HTML 3.")
        || upper.starts_with("-//W3C//DTD HTML 2.")
        || upper.starts_with("-//IETF//DTD HTML")
    {
        return DocumentMode::Quirks;
    }
    DocumentMode::NoQuirks
}

/// Split a foreign-namespace attribute name into `(HtmlNamespace, prefix_len)` when prefixed.
pub(super) fn foreign_attr_namespace(
    elem_ns: HtmlNamespace,
    attr_name: &str,
) -> (HtmlNamespace, u8) {
    if elem_ns == HtmlNamespace::Html {
        return (HtmlNamespace::Html, 0_u8);
    }
    if attr_name.starts_with("xlink:") {
        (HtmlNamespace::Xlink, 5_u8)
    } else if attr_name.starts_with("xml:") {
        (HtmlNamespace::Xml, 3_u8)
    } else if attr_name.starts_with("xmlns:") {
        (HtmlNamespace::Xmlns, 5_u8)
    } else {
        (HtmlNamespace::Html, 0_u8)
    }
}

/// Adjust camelCase SVG tag names from lowercased HTML5 tokenizer output.
pub(super) fn adjust_svg_tag_name(lower: &str) -> Option<&'static str> {
    match lower {
        "altglyph" => Some("altGlyph"),
        "altglyphdef" => Some("altGlyphDef"),
        "altglyphitem" => Some("altGlyphItem"),
        "animatecolor" => Some("animateColor"),
        "animatemotion" => Some("animateMotion"),
        "animatetransform" => Some("animateTransform"),
        "clippath" => Some("clipPath"),
        "feblend" => Some("feBlend"),
        "fecolormatrix" => Some("feColorMatrix"),
        "fecomponenttransfer" => Some("feComponentTransfer"),
        "fecomposite" => Some("feComposite"),
        "feconvolvematrix" => Some("feConvolveMatrix"),
        "fediffuselighting" => Some("feDiffuseLighting"),
        "fedisplacementmap" => Some("feDisplacementMap"),
        "fedistantlight" => Some("feDistantLight"),
        "fedropshadow" => Some("feDropShadow"),
        "feflood" => Some("feFlood"),
        "fefunca" => Some("feFuncA"),
        "fefuncb" => Some("feFuncB"),
        "fefuncg" => Some("feFuncG"),
        "fefuncr" => Some("feFuncR"),
        "fegaussianblur" => Some("feGaussianBlur"),
        "feimage" => Some("feImage"),
        "femerge" => Some("feMerge"),
        "femergenode" => Some("feMergeNode"),
        "femorphology" => Some("feMorphology"),
        "feoffset" => Some("feOffset"),
        "fepointlight" => Some("fePointLight"),
        "fespecularlighting" => Some("feSpecularLighting"),
        "fespotlight" => Some("feSpotLight"),
        "fetile" => Some("feTile"),
        "feturbulence" => Some("feTurbulence"),
        "foreignobject" => Some("foreignObject"),
        "glyphref" => Some("glyphRef"),
        "lineargradient" => Some("linearGradient"),
        "radialgradient" => Some("radialGradient"),
        "textpath" => Some("textPath"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
