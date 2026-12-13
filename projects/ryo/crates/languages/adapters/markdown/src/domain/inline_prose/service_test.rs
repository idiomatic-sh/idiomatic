//! The `prose` service's cases: classifying inline Markdown kinds.

use super::super::interface::InlineProse as _;
use super::super::types::Inline;
use super::InlineProseService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Syntax kind to classify.
type Input = Kind;
/// Inline contribution category.
type Value = Inline;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("text_node_contributes_words"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::Text),
        expect: Expect::Value(Inline::Words),
    },
    Case {
        name: CaseName("inline_code_and_line_ending_mask_words"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::InlineCode),
        expect: Expect::Value(Inline::Mask),
    },
    Case {
        name: CaseName("emphasis_holds_nested_words"),
        word: Word::Succeeds,
        input: || Kind::Node(Node::Emphasis),
        expect: Expect::Value(Inline::Holds),
    },
    Case {
        name: CaseName("markup_and_whitespace_contribute_nothing"),
        word: Word::Succeeds,
        input: || Kind::Token(Token::Whitespace),
        expect: Expect::Value(Inline::Nothing),
    },
    Case {
        name: CaseName("inline_math_masks_words"),
        word: Word::Succeeds,
        input: || Kind::Extra(Extra::InlineMath),
        expect: Expect::Value(Inline::Mask),
    },
];

/// Classifies one Markdown syntax kind.
fn subject(kind: Input) -> Value {
    InlineProseService::new(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::view(),
    )
    .inline_of(kind)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |kind| Ok(subject(kind)));
}
