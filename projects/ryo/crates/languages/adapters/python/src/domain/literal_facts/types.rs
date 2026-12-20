//! The types of the `literal_facts` concept: what a string holds, and the literal pieces of an f-string.

use crate::domain::raw_format::types::RawFormatBody;
use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::Position;

/// What a string, an f-string or a t-string holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StringValue<'b> {
    /// Its parts joined as the parser decoded them.
    Known(NameText<'b>),
    /// It interpolates: its value is made when it runs.
    Interpolated,
}

/// A literal piece of an f-string: a plain string part, or the literal text between its interpolations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LiteralPiece<'n> {
    /// The piece's node.
    pub id: Position,
    /// Its text as the parser decoded it.
    pub value: NameText<'n>,
}

/// A known primitive category and the three explicitly limited predicates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Properties {
    /// The closed primitive category.
    pub kind: NameText<'static>,
    /// Whether a numeric parser value is exactly zero.
    pub zero: Flag,
    /// Whether a decoded string or bytes parser value is empty.
    pub empty: Flag,
    /// Whether the parsed boolean is `True`.
    pub boolean: Flag,
}

/// Vocabulary and syntax access retained by one literal reader.
#[derive(Clone)]
pub(super) struct LiteralInputs<G, Voc> {
    /// Grammar node access.
    pub(super) syntax: G,
    /// Dictionary word handling.
    pub(super) vocabulary: Voc,
}

/// Outcome of classifying a node's primitive literal properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LiteralPropertiesMatch {
    /// The node is a primitive literal with these properties.
    Properties(Properties),
    /// The node is not a primitive literal.
    NotPrimitiveLiteral,
}

impl From<Option<Properties>> for LiteralPropertiesMatch {
    fn from(value: Option<Properties>) -> Self {
        match value {
            Some(properties) => Self::Properties(properties),
            None => Self::NotPrimitiveLiteral,
        }
    }
}

impl From<LiteralPropertiesMatch> for Option<Properties> {
    fn from(value: LiteralPropertiesMatch) -> Self {
        match value {
            LiteralPropertiesMatch::Properties(properties) => Some(properties),
            LiteralPropertiesMatch::NotPrimitiveLiteral => None,
        }
    }
}

/// Outcome of decoding a string or format-spec node's literal value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StringValueMatch<'b> {
    /// The node holds this decoded or interpolated string value.
    Value(StringValue<'b>),
    /// The node is not a string or format-spec literal.
    NotString,
}

impl<'b> From<Option<StringValue<'b>>> for StringValueMatch<'b> {
    fn from(value: Option<StringValue<'b>>) -> Self {
        match value {
            Some(value) => Self::Value(value),
            None => Self::NotString,
        }
    }
}

impl<'b> From<StringValueMatch<'b>> for Option<StringValue<'b>> {
    fn from(value: StringValueMatch<'b>) -> Self {
        match value {
            StringValueMatch::Value(value) => Some(value),
            StringValueMatch::NotString => None,
        }
    }
}

/// Outcome of encoding a bytes literal into lowercase hexadecimal octets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BytesHexOutcome {
    /// Hexadecimal octets were written into the output buffer.
    Written,
    /// The node is not a bytes literal.
    NotBytesLiteral,
}

/// Outcome of borrowing an ordinary string token's original body without prefix or delimiters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RawFormatBodyMatch<'a> {
    /// Borrowed body inside the validated token envelope.
    Body(RawFormatBody<'a>),
    /// The token is not a valid ordinary string token.
    NotOrdinaryString,
}

impl<'a> From<Option<RawFormatBody<'a>>> for RawFormatBodyMatch<'a> {
    fn from(value: Option<RawFormatBody<'a>>) -> Self {
        match value {
            Some(body) => Self::Body(body),
            None => Self::NotOrdinaryString,
        }
    }
}

impl<'a> From<RawFormatBodyMatch<'a>> for Option<RawFormatBody<'a>> {
    fn from(value: RawFormatBodyMatch<'a>) -> Self {
        match value {
            RawFormatBodyMatch::Body(body) => Some(body),
            RawFormatBodyMatch::NotOrdinaryString => None,
        }
    }
}

/// Reusable buffer of token or element positions collected across a syntax node.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TokenPositions(pub Vec<Position>);

impl std::ops::Deref for TokenPositions {
    type Target = Vec<Position>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for TokenPositions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
