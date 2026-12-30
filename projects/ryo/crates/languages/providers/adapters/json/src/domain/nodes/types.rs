//! Concrete RFC 8259 / JSONC AST production kinds.

/// Closed set of JSON AST production kinds, serialized in kebab-case.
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
    /// Document root (`JSON-text`).
    JsonText,
    /// Object (`{ ... }`).
    Object,
    /// Object member (`"name": value`).
    Member,
    /// Array (`[ ... ]`).
    Array,
    /// String literal (member name or string value).
    String,
    /// Number literal.
    Number,
    /// Boolean literal (`true` or `false`).
    Boolean,
    /// Null literal (`null`).
    Null,
}
