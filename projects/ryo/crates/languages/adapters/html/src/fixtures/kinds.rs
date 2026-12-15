//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it.
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{
    DOM_STRUCTURE, LEXICAL_STRUCTURE, PROPERTY_STRUCTURE, TEXT_RUN, UNREAD_TEXT,
};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{KindName, KindSample, Sample, SampleText, Why};

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    syntax_types::kinds()
        .map(|kind| KindSample {
            kind: KindName(format!("{kind:?}").into()),
            bits: syntax_types::kind_bits(kind),
            sample: sample(kind),
        })
        .collect()
}

/// How the language shows a kind of its trees: the source whose tree holds it, for a kind a relation reads, and for every other the
/// reason no relation models it.
#[must_use = "returns the demonstration sample or unread reason for this syntax kind"]
pub(crate) const fn sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(Node::SourceFile | Node::Element) => Sample::Node(SampleText("")),
        Kind::Node(Node::Document | Node::DocumentType | Node::DocumentFragment) => {
            Sample::Unread(Why(DOM_STRUCTURE))
        }
        Kind::Node(Node::Attribute) => Sample::Node(SampleText("<p title='a'>")),
        Kind::Node(Node::Text) => Sample::Unread(Why(TEXT_RUN)),
        Kind::Node(Node::Comment) => Sample::Node(SampleText("<!-- a -->")),
        Kind::Node(
            Node::Name
            | Node::Namespace
            | Node::Prefix
            | Node::Value
            | Node::PublicId
            | Node::SystemId
            | Node::DocumentMode,
        ) => Sample::Unread(Why(PROPERTY_STRUCTURE)),
        Kind::Token(
            Token::Characters | Token::Doctype | Token::StartTag | Token::EndTag | Token::Comment,
        ) => Sample::Unread(Why(LEXICAL_STRUCTURE)),
        Kind::Extra(Extra::Error) => Sample::Unread(Why(UNREAD_TEXT)),
    }
}
