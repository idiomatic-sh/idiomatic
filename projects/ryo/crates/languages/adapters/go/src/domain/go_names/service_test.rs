//! Tests for `GoNamesService`.

use super::interface::GoNames as _;
use super::types::Unresolved;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{NameText, SymbolTable as _, Symbols};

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
    let first = ryo_language::SymbolTableService.intern_derived(
        &mut symbols,
        ryo_language::ByteSlice::from(&[][..]),
        NameText::from("example.com/app"),
    );
    let second = ryo_language::SymbolTableService.intern_derived(
        &mut symbols,
        ryo_language::ByteSlice::from(&[][..]),
        NameText::from("example.com/app"),
    );
    let unknown_a = crate::fixtures::contracts::readers().names.unknown(reason);
    let unknown_b = crate::fixtures::contracts::readers()
        .names
        .unknown(Unresolved::Unnamed);
    first == second && unknown_a != unknown_b
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
