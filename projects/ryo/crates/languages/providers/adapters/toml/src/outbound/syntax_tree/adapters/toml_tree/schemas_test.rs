//! Schema conversion tests for `read_encoding`, `read_radix`, and TOML token classification.

use super::super::schemas;
use super::super::types::{IntegerRadixKind, StringForm};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::tokens::types::Token;
use toml_parser::decoder::{Encoding, IntegerRadix};

type Input = ();
type Value = (
    StringForm,
    StringForm,
    IntegerRadixKind,
    IntegerRadixKind,
    Token,
);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("decodes_toml_parser_encodings_and_radices"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((
        StringForm::Basic,
        StringForm::MlLiteral,
        IntegerRadixKind::Hex,
        IntegerRadixKind::Bin,
        Token::LiteralString,
    )),
}];

fn subject((): Input) -> Value {
    let basic = schemas::read_encoding(Encoding::BasicString);
    let ml_lit = schemas::read_encoding(Encoding::MlLiteralString);
    assert_eq!(
        schemas::read_encoding(Encoding::LiteralString),
        StringForm::Literal
    );
    assert_eq!(
        schemas::read_encoding(Encoding::MlBasicString),
        StringForm::MlBasic
    );
    let hex = schemas::read_radix(IntegerRadix::Hex);
    let bin = schemas::read_radix(IntegerRadix::Bin);
    assert_eq!(
        schemas::read_radix(IntegerRadix::Dec),
        IntegerRadixKind::Dec
    );
    assert_eq!(
        schemas::read_radix(IntegerRadix::Oct),
        IntegerRadixKind::Oct
    );
    let lit_tok = schemas::string_token(StringForm::Literal);
    (basic, ml_lit, hex, bin, lit_tok)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
