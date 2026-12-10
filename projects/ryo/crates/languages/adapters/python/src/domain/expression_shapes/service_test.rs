//! Unit tests for the `expression_shapes` service.

use super::interface::ExpressionShapes as _;
use super::service::ExpressionShapesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::tokens::types::Token;

type Input = Token;
type Value = Option<Token>;
type Failure = ();

/// Case rows checking significant vs non-significant expression tokens.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("plus_operator_is_significant"),
        word: Word::Succeeds,
        input: || Token::Plus,
        expect: Expect::Value(Some(Token::Plus)),
    },
    Case {
        name: CaseName("left_paren_is_ignored"),
        word: Word::Succeeds,
        input: || Token::Lpar,
        expect: Expect::Value(None),
    },
    Case {
        name: CaseName("comment_is_ignored"),
        word: Word::Succeeds,
        input: || Token::Comment,
        expect: Expect::Value(None),
    },
];

/// Classifies whether `token` contributes to structural expression shape.
fn subject(token: Input) -> Value {
    ExpressionShapesService.significant(token)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
