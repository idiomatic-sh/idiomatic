//! Concrete WHATWG HTML5 AST production kinds.

/// Closed set of HTML5 AST production kinds, serialized in kebab-case.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Document root (`Document`).
    Document,
    /// Document type declaration (`<!DOCTYPE ...>`).
    DocumentType,
    /// HTML, SVG, or `MathML` element (`<tag ...>...</tag>`).
    Element,
    /// Element attribute (`name="value"` or boolean `name`).
    Attribute,
    /// Character data text node.
    Text,
    /// HTML comment node (`<!-- ... -->`).
    Comment,
    /// Template content document fragment.
    DocumentFragment,
}
