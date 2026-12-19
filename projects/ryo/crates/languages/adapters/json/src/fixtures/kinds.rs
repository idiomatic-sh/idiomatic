//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason
//! no relation reads it.
use super::contract::{KindName, KindSample, Sample, SampleText, Why};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{PUNCTUATION, THROUGH_PARTS, TRIVIA, UNREAD_TEXT};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::KindBits;
use strum::IntoEnumIterator as _;

/// Independently enumerate all declared grammar variants in storage order.
pub(crate) fn all() -> impl Iterator<Item = Kind> {
    Node::iter()
        .map(Kind::Node)
        .chain(Token::iter().map(Kind::Token))
        .chain(Extra::iter().map(Kind::Extra))
}

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    all()
        .map(|kind| KindSample {
            kind: KindName(format!("{kind:?}")),
            bits: KindBits::from(kind),
            sample: sample(kind),
        })
        .collect()
}

/// How the language shows a kind of its trees: the source whose tree holds it, for a kind a
/// relation reads, and for every other the reason no relation models it.
#[must_use = "returns the conformance sample or unread reason for a JSON kind"]
pub(crate) const fn sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(Node::JsonText) => Sample::Node(SampleText("")),
        Kind::Node(Node::Object) => Sample::Node(SampleText("{}")),
        Kind::Node(Node::Array) => Sample::Node(SampleText("[]")),
        Kind::Node(Node::Member) => Sample::Unread(Why(THROUGH_PARTS)),
        Kind::Token(Token::String) => Sample::Token(SampleText("\"a\"")),
        Kind::Token(Token::Number) => Sample::Token(SampleText("1")),
        Kind::Token(Token::True) => Sample::Token(SampleText("true")),
        Kind::Token(Token::False) => Sample::Token(SampleText("false")),
        Kind::Token(Token::Null) => Sample::Token(SampleText("null")),
        Kind::Token(
            Token::BeginArray
            | Token::BeginObject
            | Token::EndArray
            | Token::EndObject
            | Token::NameSeparator
            | Token::ValueSeparator,
        ) => Sample::Unread(Why(PUNCTUATION)),
        Kind::Token(Token::Ws) => Sample::Unread(Why(TRIVIA)),
        Kind::Extra(Extra::LineComment) => Sample::Token(SampleText("// c\n")),
        Kind::Extra(Extra::BlockComment) => Sample::Token(SampleText("/* c */")),
        Kind::Extra(Extra::Error) => Sample::Unread(Why(UNREAD_TEXT)),
    }
}
