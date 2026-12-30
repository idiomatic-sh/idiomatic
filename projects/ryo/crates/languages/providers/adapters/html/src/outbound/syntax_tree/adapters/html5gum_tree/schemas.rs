//! Pure span conversions, node classification, and HTML5 schema tables for `html5gum_tree`.

use super::types::{
    ArenaNode, ArenaNodeKind, CloseTagMatch, DoctypeIdent, DoctypeQuirkForce, ForeignAttrNs,
    HtmlBytePos, HtmlNamespace, HtmlQuirksKind, HtmlSlice, IdRefKind, ImplicitCloseRule, PrefixLen,
    SecondaryCloseRule, SvgTagName,
};
use crate::domain::nodes::types::Node;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Flag, Offset};

/// Half-open BOM-stripped byte range paired with the file's leading BOM offset.
pub(super) struct HtmlSpanSchema {
    /// Inclusive byte start in BOM-stripped source.
    pub(super) start: HtmlBytePos,
    /// Exclusive byte end in BOM-stripped source.
    pub(super) end: HtmlBytePos,
    /// Leading BOM byte shift.
    pub(super) bom: Offset,
}

impl From<HtmlSpanSchema> for ByteSpan {
    fn from(schema: HtmlSpanSchema) -> Self {
        let shift = u32::from(schema.bom);
        let lo = usize_to_u32(schema.start.0).saturating_add(shift);
        let hi = usize_to_u32(schema.end.0).saturating_add(shift).max(lo);
        Self {
            start: Offset::from(lo),
            end: Offset::from(hi),
        }
    }
}

/// Convert a validated `u32` arena index or byte offset into `usize`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "HTML u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert a validated `usize` byte offset or arena index into `u32`.
#[inline]
pub(super) fn usize_to_u32(value: usize) -> u32 {
    if let Ok(narrow) = u32::try_from(value) {
        return narrow;
    }
    assert!(
        u32::try_from(value).is_ok(),
        "HTML index {value} exceeded u32::MAX despite open_tree length check"
    );
    std::process::abort()
}

/// Validate that the complete original source length fits in `Offset` and 31-bit `TextRef` spans.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) if len < (1_u32 << 31_u32) => Ok(Offset::from(len)),
        Ok(_) | Err(_) => Err(WalkError::Library),
    }
}

/// Convert local 0-based byte bounds (after BOM) into an original-file `ByteSpan`.
#[inline]
pub(super) fn offset_span(start: usize, end: usize, bom: Offset) -> ByteSpan {
    ByteSpan::from(HtmlSpanSchema {
        start: HtmlBytePos(start),
        end: HtmlBytePos(end),
        bom,
    })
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

/// Resolve the AST `Node` kind of an `ArenaNodeKind`.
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

/// Half-open UTF-8 byte span of an `ArenaNode` in original file coordinates.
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

/// Zero-allocation ASCII case-insensitive prefix test.
#[inline]
fn starts_with_ascii_ci(haystack: &str, prefix: &str) -> Flag {
    let matched = haystack
        .as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()));
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Resolve HTML5 document quirks kind from a parsed `<!DOCTYPE ...>` declaration.
pub(super) fn resolve_doctype_quirks(
    name: HtmlSlice<'_>,
    public_id: DoctypeIdent<'_>,
    system_id: DoctypeIdent<'_>,
    force_quirks: DoctypeQuirkForce,
) -> HtmlQuirksKind {
    if force_quirks == DoctypeQuirkForce::Forced || !name.0.eq_ignore_ascii_case("html") {
        return HtmlQuirksKind::Quirks;
    }
    let DoctypeIdent::Present(pub_id) = public_id else {
        return HtmlQuirksKind::NoQuirks;
    };
    if starts_with_ascii_ci(pub_id.0, "-//W3C//DTD XHTML 1.0 FRAMESET//") == Flag::Raised
        || starts_with_ascii_ci(pub_id.0, "-//W3C//DTD XHTML 1.0 TRANSITIONAL//") == Flag::Raised
    {
        return HtmlQuirksKind::LimitedQuirks;
    }
    if starts_with_ascii_ci(pub_id.0, "-//W3C//DTD HTML 4.01 FRAMESET//") == Flag::Raised
        || starts_with_ascii_ci(pub_id.0, "-//W3C//DTD HTML 4.01 TRANSITIONAL//") == Flag::Raised
    {
        return match system_id {
            DoctypeIdent::Present(_) => HtmlQuirksKind::LimitedQuirks,
            DoctypeIdent::Absent => HtmlQuirksKind::Quirks,
        };
    }
    if starts_with_ascii_ci(pub_id.0, "-//W3C//DTD HTML 4.0 ") == Flag::Raised
        || starts_with_ascii_ci(pub_id.0, "-//W3C//DTD HTML 3.") == Flag::Raised
        || starts_with_ascii_ci(pub_id.0, "-//W3C//DTD HTML 2.") == Flag::Raised
        || starts_with_ascii_ci(pub_id.0, "-//IETF//DTD HTML") == Flag::Raised
    {
        return HtmlQuirksKind::Quirks;
    }
    HtmlQuirksKind::NoQuirks
}

/// Split a foreign-namespace attribute name into `ForeignAttrNs` when prefixed.
pub(super) fn foreign_attr_namespace(elem_ns: HtmlNamespace, attr_name: &str) -> ForeignAttrNs {
    if elem_ns == HtmlNamespace::Html {
        return ForeignAttrNs {
            ns: HtmlNamespace::Html,
            prefix_len: PrefixLen(0_u8),
        };
    }
    if attr_name.starts_with("xlink:") {
        ForeignAttrNs {
            ns: HtmlNamespace::Xlink,
            prefix_len: PrefixLen(5_u8),
        }
    } else if attr_name.starts_with("xml:") {
        ForeignAttrNs {
            ns: HtmlNamespace::Xml,
            prefix_len: PrefixLen(3_u8),
        }
    } else if attr_name.starts_with("xmlns:") {
        ForeignAttrNs {
            ns: HtmlNamespace::Xmlns,
            prefix_len: PrefixLen(5_u8),
        }
    } else {
        ForeignAttrNs {
            ns: HtmlNamespace::Html,
            prefix_len: PrefixLen(0_u8),
        }
    }
}

/// Adjust camelCase SVG tag names from lowercased HTML5 tokenizer output.
pub(super) fn adjust_svg_tag_name(lower: &str) -> SvgTagName {
    const TABLE: &[(&str, &str)] = &[
        ("altglyph", "altGlyph"),
        ("altglyphdef", "altGlyphDef"),
        ("altglyphitem", "altGlyphItem"),
        ("animatecolor", "animateColor"),
        ("animatemotion", "animateMotion"),
        ("animatetransform", "animateTransform"),
        ("clippath", "clipPath"),
        ("feblend", "feBlend"),
        ("fecolormatrix", "feColorMatrix"),
        ("fecomponenttransfer", "feComponentTransfer"),
        ("fecomposite", "feComposite"),
        ("feconvolvematrix", "feConvolveMatrix"),
        ("fediffuselighting", "feDiffuseLighting"),
        ("fedisplacementmap", "feDisplacementMap"),
        ("fedistantlight", "feDistantLight"),
        ("fedropshadow", "feDropShadow"),
        ("feflood", "feFlood"),
        ("fefunca", "feFuncA"),
        ("fefuncb", "feFuncB"),
        ("fefuncg", "feFuncG"),
        ("fefuncr", "feFuncR"),
        ("fegaussianblur", "feGaussianBlur"),
        ("feimage", "feImage"),
        ("femerge", "feMerge"),
        ("femergenode", "feMergeNode"),
        ("femorphology", "feMorphology"),
        ("feoffset", "feOffset"),
        ("fepointlight", "fePointLight"),
        ("fespecularlighting", "feSpecularLighting"),
        ("fespotlight", "feSpotLight"),
        ("fetile", "feTile"),
        ("feturbulence", "feTurbulence"),
        ("foreignobject", "foreignObject"),
        ("glyphref", "glyphRef"),
        ("lineargradient", "linearGradient"),
        ("radialgradient", "radialGradient"),
        ("textpath", "textPath"),
    ];
    if let Ok(idx) = TABLE.binary_search_by_key(&lower, |&(key, _)| key)
        && let Some(&(_, canonical)) = TABLE.get(idx)
    {
        return SvgTagName::Adjusted(HtmlSlice(canonical));
    }
    SvgTagName::Unchanged
}

/// Classify whether `(tag, attr_name)` is an HTML5 / WAI-ARIA single or list IDREF attribute.
#[inline]
pub(super) fn classify_idref_attr(tag: HtmlSlice<'_>, attr_name: HtmlSlice<'_>) -> IdRefKind {
    if matches!(
        (tag.0, attr_name.0),
        ("label", "for")
            | ("input", "list")
            | (
                "button" | "fieldset" | "input" | "object" | "output" | "select" | "textarea",
                "form"
            )
            | (_, "aria-activedescendant" | "aria-errormessage")
    ) {
        IdRefKind::Single
    } else if matches!(
        (tag.0, attr_name.0),
        ("output", "for")
            | ("td" | "th", "headers")
            | (
                _,
                "aria-labelledby"
                    | "aria-describedby"
                    | "aria-controls"
                    | "aria-owns"
                    | "aria-details"
                    | "aria-flowto"
            )
    ) {
        IdRefKind::List
    } else {
        IdRefKind::None
    }
}

/// Resolve any secondary implicit close rule triggered before opening `tag`.
#[inline]
pub(super) fn secondary_close_rule(tag: HtmlSlice<'_>) -> SecondaryCloseRule {
    let name = tag.0;
    if name == "li" {
        SecondaryCloseRule::Rule(ImplicitCloseRule::ListItem)
    } else if matches!(name, "dd" | "dt") {
        SecondaryCloseRule::Rule(ImplicitCloseRule::DefTerm)
    } else if name == "option" {
        SecondaryCloseRule::Rule(ImplicitCloseRule::SelectOption)
    } else if name == "optgroup" {
        SecondaryCloseRule::Rule(ImplicitCloseRule::SelectOptgroup)
    } else if matches!(name, "rp" | "rt") {
        SecondaryCloseRule::Rule(ImplicitCloseRule::RubyText)
    } else if matches!(name, "td" | "th") {
        SecondaryCloseRule::Rule(ImplicitCloseRule::TableCell)
    } else if name == "tr" {
        SecondaryCloseRule::Rule(ImplicitCloseRule::TableRow)
    } else if matches!(name, "tbody" | "thead" | "tfoot") {
        SecondaryCloseRule::Rule(ImplicitCloseRule::TableSection)
    } else if name == "colgroup" {
        SecondaryCloseRule::Rule(ImplicitCloseRule::TableColgroup)
    } else if name == "caption" {
        SecondaryCloseRule::Rule(ImplicitCloseRule::TableCaption)
    } else {
        SecondaryCloseRule::None
    }
}

/// Classify whether `open_name` is a target or stop boundary for `rule` without linear slice scans.
#[inline]
pub(super) fn classify_close_tag(
    rule: ImplicitCloseRule,
    open_name: HtmlSlice<'_>,
) -> CloseTagMatch {
    let name = open_name.0;
    let is_target = match rule {
        ImplicitCloseRule::Paragraph => name == "p",
        ImplicitCloseRule::ListItem => name == "li",
        ImplicitCloseRule::DefTerm => matches!(name, "dd" | "dt"),
        ImplicitCloseRule::SelectOption => name == "option",
        ImplicitCloseRule::SelectOptgroup => matches!(name, "option" | "optgroup"),
        ImplicitCloseRule::RubyText => matches!(name, "rp" | "rt"),
        ImplicitCloseRule::TableCell => matches!(name, "td" | "th"),
        ImplicitCloseRule::TableRow => matches!(name, "td" | "th" | "tr"),
        ImplicitCloseRule::TableSection => {
            matches!(name, "td" | "th" | "tr" | "tbody" | "thead" | "tfoot")
        }
        ImplicitCloseRule::TableColgroup => name == "colgroup",
        ImplicitCloseRule::TableCaption => matches!(
            name,
            "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" | "colgroup" | "caption"
        ),
    };
    if is_target {
        return CloseTagMatch::Target;
    }
    let is_stop = match rule {
        ImplicitCloseRule::Paragraph => matches!(
            name,
            "applet"
                | "button"
                | "caption"
                | "html"
                | "marquee"
                | "object"
                | "table"
                | "td"
                | "template"
                | "th"
        ),
        ImplicitCloseRule::ListItem => matches!(name, "ol" | "ul" | "menu" | "template"),
        ImplicitCloseRule::DefTerm => matches!(name, "dl" | "template"),
        ImplicitCloseRule::SelectOption => matches!(name, "select" | "optgroup" | "template"),
        ImplicitCloseRule::SelectOptgroup => matches!(name, "select" | "template"),
        ImplicitCloseRule::RubyText => matches!(name, "ruby" | "template"),
        ImplicitCloseRule::TableCell => matches!(name, "tr" | "table" | "template"),
        ImplicitCloseRule::TableRow => {
            matches!(name, "tbody" | "thead" | "tfoot" | "table" | "template")
        }
        ImplicitCloseRule::TableSection
        | ImplicitCloseRule::TableColgroup
        | ImplicitCloseRule::TableCaption => matches!(name, "table" | "template"),
    };
    if is_stop {
        CloseTagMatch::Stop
    } else {
        CloseTagMatch::Continue
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
