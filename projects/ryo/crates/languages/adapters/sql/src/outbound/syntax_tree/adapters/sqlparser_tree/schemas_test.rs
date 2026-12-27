//! Schema conversion tests for `token_kind`, `token_significance`, and `span_to_byte_span`.

use super::super::types::{LineIndex, OffsetOverflow, SqlSource};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::connection::errors::WalkError;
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
    let mut lines = LineIndex {
        lines: Vec::new(),
        utf8_col_bytes: Vec::new(),
        utf8_index_steps: 0_usize,
    };
    super::build_line_index(src, &mut lines);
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

#[test]
fn rejects_unrepresentable_source_len_and_bom_overflow() {
    let max_u32 = usize::try_from(u32::MAX).expect("64-bit usize holds u32::MAX");
    assert_eq!(
        super::validate_source_len(max_u32),
        Ok(Offset::from(u32::MAX))
    );
    if let Some(over_max) = max_u32.checked_add(1_usize) {
        assert_eq!(
            super::validate_source_len(over_max),
            Err(WalkError::Library)
        );
        assert_eq!(
            super::checked_offset(over_max, Offset::from(0_u32)),
            Err(OffsetOverflow)
        );
    }
    assert_eq!(
        super::checked_offset(max_u32 - 3_usize, Offset::from(3_u32)),
        Ok(Offset::from(u32::MAX))
    );
    assert_eq!(
        super::checked_offset(max_u32 - 2_usize, Offset::from(3_u32)),
        Err(OffsetOverflow)
    );
    assert_eq!(
        super::checked_offset(max_u32, Offset::from(1_u32)),
        Err(OffsetOverflow)
    );
}
