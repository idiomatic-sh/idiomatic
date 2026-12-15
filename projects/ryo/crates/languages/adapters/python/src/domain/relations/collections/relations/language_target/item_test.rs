//! Check `language_target` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::LanguageTargetExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::LanguageTarget;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("language_target_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/language_target/input.py"
                    ),
                )],
                relations::named("language_target"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("empty_module_uses_default_target"),
        word: Word::Succeeds,
        input: || {
            Source::Sample(
                "",
                reading::expected_rows(&[LanguageTargetExpectedRow {
                    file: reading::file("item.py"),
                    major: reading::number(3),
                    minor: reading::number(15),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::language_target::item::",
        stringify!(LanguageTargetItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<LanguageTarget>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
