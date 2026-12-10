//! Tests for `GoNamesService`.

use super::interface::GoNames as _;
use super::service::GoNamesService;
use super::types::Unresolved;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{NameText, Symbols};

type Input = Unresolved;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unknown_reasons_produce_distinct_unknown_symbols"),
        word: Word::Succeeds,
        input: || Unresolved::DynamicCallee,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("named_symbol_interns_consistently"),
        word: Word::Succeeds,
        input: || Unresolved::AmbiguousKey,
        expect: Expect::Value(true),
    },
];

fn subject(reason: Input) -> Value {
    let mut symbols = Symbols::default();
    let first = GoNamesService.named_symbol(&mut symbols, NameText::from("example.com/app"));
    let second = GoNamesService.named_symbol(&mut symbols, NameText::from("example.com/app"));
    let unknown_a = GoNamesService.unknown(reason);
    let unknown_b = GoNamesService.unknown(Unresolved::Unnamed);
    first == second && unknown_a != unknown_b
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
