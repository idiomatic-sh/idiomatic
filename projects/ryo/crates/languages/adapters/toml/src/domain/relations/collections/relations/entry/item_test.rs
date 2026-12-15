//! Check `entry` through the worker's production reader.
use super::super::fixtures::contract as fixtures_contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::EntryExpectedRow;
use crate::fixtures::reading::SHOWN;
use crate::fixtures::{contract, reading};
use ryo_language::{Entry, RelationsItem as _};
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("entry_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "entry/input.toml",
                include_bytes!("../../../../../../tests/fixtures/relations/entry/input.toml"),
            )
        },
        expect: Expect::Value(20),
    },
    Case {
        name: CaseName("missing_value_preserves_the_key_and_reports_partial_coverage"),
        word: Word::Succeeds,
        input: || {
            let reference = contract::expected_rows(&[EntryExpectedRow {
                decoded: contract::name(""),
                key: contract::name("missing"),
                kind: contract::name("string"),
                occurrence: contract::node(3),
                ordinal: contract::number(0),
                owner: contract::node(0),
                file: contract::file(SHOWN),
                span: contract::span((1, 1), (1, 8)),
                text: contract::name(""),
                boolean: false,
                integer: contract::number(0),
                float: contract::name(""),
                datetime: contract::name(""),
                radix: contract::number(0),
            }]);
            let reason = "the key has no value TOML reads: it is missing, or the library reads it only as a string it refuses";
            Source::sample(b"missing =\n", reference.rows).partial(reason)
        },
        expect: Expect::Value(1),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::entry::item::",
        stringify!(EntryItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    fixtures_contract::check_with(source, Entry::kinds(), |path, source| {
        point
            .verify_once(|| reader.read_at::<Entry>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

/// Each stage of a production fill must use the worker's recorder and leave storage independent.
#[test]
fn worker_measures_entry_dependencies() {
    for name in [
        "toml.walk.finished",
        "ryo_toml::domain::walked_documents::service::FileViews.build",
        "ryo_toml::domain::documents::service::DocumentReader.visit_document",
        "ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows",
        "ryo_toml::domain::model::service::ModelService.clear",
        "ryo_toml::domain::key_slots::service::SlotReset.clear",
    ] {
        let point = PointProbe::new(name);
        let reader = reading::new(point.worker(), point.storage());
        let source = Source::fixture(
            "entry/input.toml",
            include_bytes!("../../../../../../tests/fixtures/relations/entry/input.toml"),
        );
        let count = fixtures_contract::check_with(source, Entry::kinds(), |path, bytes| {
            point
                .verify_once(|| reader.read_at::<Entry>(path, bytes))
                .expect("one worker measurement for this entry dependency")
        });
        assert_eq!(count, 20);
    }
}
