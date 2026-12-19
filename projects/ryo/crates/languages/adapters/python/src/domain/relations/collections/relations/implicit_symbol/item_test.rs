//! Check `implicit_symbol` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::{contracts, relations};
use ryo_language::ImplicitSymbol;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("implicit_symbol_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/implicit_symbol/input.py"
                    ),
                )],
                relations::named("implicit_symbol"),
            )
        },
        expect: Expect::Value(173),
    },
    Case {
        name: CaseName("binding_does_not_change_potential_names"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[("input.py", "len = 1")],
                relations::named("implicit_symbol"),
            )
        },
        expect: Expect::Value(173),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::implicit_symbol::item::",
        stringify!(ImplicitSymbolItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<ImplicitSymbol>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
