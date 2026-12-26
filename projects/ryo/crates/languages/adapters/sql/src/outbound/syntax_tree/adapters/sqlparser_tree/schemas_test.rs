//! Schema conversion tests for `token_kind`, `token_significance`, and `span_to_byte_span`.

use super::super::types::{LineStart, SqlSource};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{Flag, Offset};
use sqlparser::ast::{BinaryOperator, UnaryOperator};
use sqlparser::keywords::Keyword;
use sqlparser::tokenizer::{Location, Span, Token, Whitespace, Word as ParserWord};

type Input = ();
type Value = (Kind, TokenSignificance, SqlToken, SqlToken, u32, u32, Flag);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("converts_sqlparser_tokens_operators_and_spans"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((
        Kind::Extra(Extra::LineComment),
        TokenSignificance::Trivia,
        SqlToken::Neq,
        SqlToken::Minus,
        9_u32,
        13_u32,
        Flag::Raised,
    )),
}];

fn subject((): Input) -> Value {
    let comment = Token::Whitespace(Whitespace::SingleLineComment {
        comment: String::from(" hi"),
        prefix: String::from("--"),
    });
    let comment_kind = super::token_kind(&comment);
    let comment_sig = super::token_significance(&comment);
    let kw = Token::Word(ParserWord {
        value: String::from("SELECT"),
        quote_style: None,
        keyword: Keyword::SELECT,
    });
    assert_eq!(super::token_kind(&kw), Kind::Token(SqlToken::Keyword));
    assert_eq!(
        super::token_significance(&kw),
        TokenSignificance::Significant
    );
    let neq = super::binary_op_token(&BinaryOperator::NotEq);
    let minus = super::unary_op_token(UnaryOperator::Minus);
    let src = SqlSource("SELECT a\nFROM t;\n");
    let lines = [LineStart(0), LineStart(9)];
    let span = super::span_to_byte_span(
        Span::new(Location::new(2, 1), Location::new(2, 5)),
        &lines,
        src,
        Offset::from(0_u32),
    );
    let leaf = super::node_is_leaf(Node::ColumnRef);
    (
        comment_kind,
        comment_sig,
        neq,
        minus,
        u32::from(span.start),
        u32::from(span.end),
        leaf,
    )
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
