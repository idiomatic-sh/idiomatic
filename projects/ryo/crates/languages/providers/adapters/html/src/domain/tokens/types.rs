//! Closed set of WHATWG HTML5 lexical token kinds.

/// Every lexical token emitted by the HTML5 tokenizer.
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
pub(crate) enum Token {
    /// Document type declaration token (`<!DOCTYPE ...>`).
    #[strum(serialize = "doctype-token")]
    Doctype,
    /// Opening or self-closing tag token (`<tag ...>`).
    StartTag,
    /// Closing tag token (`</tag>`).
    EndTag,
    /// Comment token (`<!-- ... -->`).
    #[strum(serialize = "comment-token")]
    Comment,
    /// Contiguous character data run.
    Characters,
    /// Unrecognized or malformed lexical byte slice.
    ErrorLex,
}
