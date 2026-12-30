//! Schema conversion tests for `token_kind`, `token_significance`, and at-rule classification.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as Lexeme;
use crate::outbound::syntax_tree::adapters::cssparser_tree::types::{
    AtRuleBody, CssSlice, TokenPieces,
};
use cssparser::{CowRcStr, Token};
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;

type Input = ();
type Value = (Kind, TokenSignificance, TokenPieces, AtRuleBody, AtRuleBody);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("converts_cssparser_tokens_and_at_rule_bodies"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((
        Kind::Extra(Extra::Comment),
        TokenSignificance::Trivia,
        TokenPieces::TwoDelims,
        AtRuleBody::Rules,
        AtRuleBody::Components,
    )),
}];

fn subject((): Input) -> Value {
    let comment = Token::Comment("hello");
    let comment_kind = super::token_kind(&comment);
    let comment_sig = super::token_significance(&comment);
    let ident = Token::Ident(CowRcStr::from("color"));
    assert_eq!(super::token_kind(&ident), Kind::Token(Lexeme::Ident));
    assert_eq!(
        super::token_significance(&ident),
        TokenSignificance::Significant
    );
    let include_pieces = super::token_pieces(&Token::IncludeMatch);
    let media_body = super::at_rule_body(CssSlice("-webkit-keyframes"));
    let custom_body = super::at_rule_body(CssSlice("unknown-at-rule"));
    (
        comment_kind,
        comment_sig,
        include_pieces,
        media_body,
        custom_body,
    )
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
