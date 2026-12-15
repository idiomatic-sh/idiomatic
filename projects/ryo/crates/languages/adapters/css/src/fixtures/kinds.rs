//! How each kind of the language's trees is shown: the source whose tree holds it, or the reason no relation reads it.

use super::contract::{KindName, KindSample, Sample, SampleText, Why};
use crate::domain::extras::types::{Content, Extra};
use crate::domain::nodes::constants::STRUCTURE;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::UNREAD_TEXT;
use crate::domain::syntax::types::{Kind, kind_bits, kind_name, kinds};
use crate::domain::tokens::constants::{BROKEN, COMPONENT, NEVER_MADE, PUNCTUATION, TRIVIA};
use crate::domain::tokens::types::Token;

/// Every kind, in the order of their numbers, with how the language shows it.
pub(super) fn shown() -> Vec<KindSample> {
    kinds()
        .map(|kind| KindSample {
            kind: KindName(<&str>::from(kind_name(kind)).into()),
            bits: kind_bits(kind),
            sample: sample(kind),
        })
        .collect()
}

/// How the language shows a node: the source whose tree holds it, or why no relation reads it.
const fn node(node: Node) -> Sample {
    match node {
        Node::Stylesheet => Sample::Node(SampleText("")),
        Node::AtRule => Sample::Node(SampleText("@import \"a.css\";")),
        Node::Function => Sample::Node(SampleText("a { b: url(\"c.png\") }")),
        Node::QualifiedRule | Node::Declaration | Node::SimpleBlock => {
            Sample::Unread(Why(STRUCTURE))
        }
    }
}

/// How the language shows a token: the source whose tree holds it, or why no relation reads it.
const fn token(token: Token) -> Sample {
    match token {
        Token::String => Sample::Token(SampleText("a { b: \"c\" }")),
        Token::Url => Sample::Token(SampleText("a { b: url(c.png) }")),
        Token::Ident
        | Token::Function
        | Token::AtKeyword
        | Token::Hash
        | Token::Delim
        | Token::Number
        | Token::Percentage
        | Token::Dimension => Sample::Unread(Why(COMPONENT)),
        Token::UnicodeRange => Sample::Unread(Why(NEVER_MADE)),
        Token::Whitespace => Sample::Unread(Why(TRIVIA)),
        Token::Cdo
        | Token::Cdc
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::LeftSquare
        | Token::RightSquare
        | Token::LeftParenthesis
        | Token::RightParenthesis
        | Token::LeftCurly
        | Token::RightCurly => Sample::Unread(Why(PUNCTUATION)),
        Token::BadString | Token::BadUrl => Sample::Unread(Why(BROKEN)),
    }
}

/// What the decoding drops.
const DECODING: &str =
    "a byte order mark, which the decoding drops: `syntax_tree` holds it as it stands";

/// What `extra` is to the readers.
#[must_use = "discarding the returned value drops computed data"]
const fn content(extra: Extra) -> Content {
    match extra {
        Extra::Comment => Content::Read,
        Extra::ByteOrderMark | Extra::Error => Content::Kept,
    }
}

/// How the language shows an extra: a comment by its source, and why no relation reads the others.
const fn extra(extra: Extra) -> Sample {
    match (extra, content(extra)) {
        (Extra::Comment, Content::Read) => Sample::Token(SampleText("/* a */")),
        (Extra::ByteOrderMark, Content::Read | Content::Kept) => Sample::Unread(Why(DECODING)),
        (Extra::Error, Content::Read | Content::Kept) | (Extra::Comment, Content::Kept) => {
            Sample::Unread(Why(UNREAD_TEXT))
        }
    }
}

/// How the language shows a kind of its trees.
#[must_use = "returns the kind demonstration sample"]
pub(crate) const fn sample(kind: Kind) -> Sample {
    match kind {
        Kind::Node(each) => node(each),
        Kind::Token(each) => token(each),
        Kind::Extra(each) => extra(each),
    }
}

/// Verify the classification that selects each extra kind sample.
#[cfg(test)]
mod extra_cases {

    use super::{Content, Extra, content};

    use crate::cases::{Case, CaseName, Expect, Word, run};

    /// An extra.
    type Input = Extra;
    /// What it is to the readers.
    type Value = Content;
    /// Infallible unit test.
    type Failure = ();

    /// The rows of this part's cases.
    const CASES: &[Case<Input, Value, Failure>] = &[
        Case {
            name: CaseName("a_comment_is_read"),
            word: Word::Succeeds,
            input: || Extra::Comment,
            expect: Expect::Value(Content::Read),
        },
        Case {
            name: CaseName("a_byte_order_mark_is_kept"),
            word: Word::Succeeds,
            input: || Extra::ByteOrderMark,
            expect: Expect::Value(Content::Kept),
        },
    ];

    /// Runs the extras content classifier.
    const fn subject(extra: Input) -> Value {
        content(extra)
    }

    #[test]
    fn succeeds() {
        run(CASES, Word::Succeeds, |extra| {
            Ok::<Value, Failure>(subject(extra))
        });
    }
}
