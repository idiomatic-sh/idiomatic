//! The types of the `tokens` concept: plain data, public fields and derives, with no constructor and no inherent impl. A token is named
//! as the standard names it, in kebab case.

/// What a token of a typescript syntax tree is. One closed list, each name once.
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
    /// The standard’s `Boolean` kind.
    Boolean,
    /// The standard’s `IdentifierToken` kind.
    #[strum(serialize = "identifier-token")]
    Identifier,
    /// The standard’s `JSXIdentifierToken` kind.
    #[strum(serialize = "jsx-identifier-token")]
    JsxIdentifier,
    /// The standard’s `PrivateIdentifierToken` kind.
    #[strum(serialize = "private-identifier-token")]
    PrivateIdentifier,
    /// The standard’s `JSXTextToken` kind.
    #[strum(serialize = "jsx-text-token")]
    JsxText,
    /// The standard’s `Keyword` kind.
    Keyword,
    /// The standard’s `Null` kind.
    Null,
    /// The standard’s `Numeric` kind.
    Numeric,
    /// The standard’s `Punctuator` kind.
    Punctuator,
    /// The standard’s `RegularExpression` kind.
    RegularExpression,
    /// The standard’s `String` kind.
    String,
    /// The standard’s `Template` kind.
    Template,
    /// The standard’s `Block` kind.
    Block,
    /// The standard’s `Line` kind.
    Line,
}
