//! The `tokens` vocabulary cases: each kind is named in kebab case, every name once.

use super::constants::STANDARD;
use super::types::Token;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use strum::IntoEnumIterator as _;

type Input = Token;
type Value = (&'static str, &'static str);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("a_kind_is_named_in_kebab_case_and_every_name_once"),
    word: Word::Succeeds,
    input: || Token::FstringStart,
    expect: Expect::Value(("fstring-start", "CPython 3.15.0rc2 token")),
}];

fn subject(kind: Input) -> Result<Value, Failure> {
    let mut names: Vec<&str> = Token::iter()
        .map(|each| <&str>::from(syntax_types::kind_name(Kind::Token(each))))
        .collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    if names.len() != count {
        return Err(());
    }
    Ok((
        <&str>::from(syntax_types::kind_name(Kind::Token(kind))),
        STANDARD,
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
