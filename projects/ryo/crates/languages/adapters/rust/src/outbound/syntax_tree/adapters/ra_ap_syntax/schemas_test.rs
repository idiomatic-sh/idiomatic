//! Prove production and lexical vocabulary mappings.
use super::GrammarSchema;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::{nodes::types::Node, syntax::types::Kind, tokens::types::Token};
use ra_ap_syntax::SyntaxKind;
type Input = SyntaxKind;
type Value = Kind;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("binary_expression"),
        word: Word::Succeeds,
        input: || SyntaxKind::BIN_EXPR,
        expect: Expect::Value(Kind::Node(Node::BinExpr)),
    },
    Case {
        name: CaseName("plus_token"),
        word: Word::Succeeds,
        input: || SyntaxKind::PLUS,
        expect: Expect::Value(Kind::Token(Token::Plus)),
    },
];
fn subject(input: Input) -> Value {
    GrammarSchema(input).into()
}
#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
