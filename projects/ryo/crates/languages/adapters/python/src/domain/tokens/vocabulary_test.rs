//! The `tokens` vocabulary cases: each kind is named in kebab case, every name once.
use super::constants::STANDARD;
use super::types::Token;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use strum::IntoEnumIterator as _;

/// The page of the pinned standards, which names each standard and its version.
const PINNED: &str = include_str!("../../../tests/fixtures/standard/README.md");

/// One kind.
type Input = Token;
/// Its name, and whether the pinned standard's page names the standard; a name given twice fails the row.
type Value = (&'static str, bool);
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("a_kind_is_named_in_kebab_case_and_every_name_once"),
    word: Word::Succeeds,
    input: || Token::FstringStart,
    expect: Expect::Value(("fstring-start", true)),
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
        PINNED.contains(STANDARD),
    ))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
