//! Check `implicit_symbol` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::ImplicitSymbol;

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
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::implicit_symbol::item::",
        stringify!(ImplicitSymbolItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<ImplicitSymbol>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
