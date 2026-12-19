//! Check `entry` through the worker's production reader.

use super::super::fixtures::contract::{self, Source};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::{self as expected, EntryExpectedRow};
use crate::fixtures::reading;
use crate::fixtures::reading::SHOWN;
use ryo_language::Entry;
use ryo_language::RelationsItem as _;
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
            let reference = expected::expected_rows(&[EntryExpectedRow {
                decoded: expected::name(""),
                key: expected::name("missing"),
                kind: expected::name("string"),
                occurrence: expected::node(3),
                ordinal: expected::number(0),
                owner: expected::node(0),
                file: expected::file(SHOWN),
                span: expected::span((1, 1), (1, 8)),
                text: expected::name(""),
                boolean: false,
                integer: expected::number(0),
                float: expected::name(""),
                datetime: expected::name(""),
                radix: expected::number(0),
            }]);
            let reason = "the key has no value TOML reads: it is missing, or the library reads it only as a string it refuses";
            Source::sample(b"missing =\n", reference.rows).partial(reason)
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("refused_table_hides_its_pairs_until_a_valid_array_header"),
        word: Word::Succeeds,
        input: || {
            let reference = expected::expected_rows(&[
                EntryExpectedRow {
                    decoded: expected::name(""),
                    key: expected::name("a"),
                    kind: expected::name("integer"),
                    occurrence: expected::node(3),
                    ordinal: expected::number(0),
                    owner: expected::node(0),
                    file: expected::file(SHOWN),
                    span: expected::span((1, 1), (1, 2)),
                    text: expected::name("1"),
                    boolean: false,
                    integer: expected::number(1),
                    float: expected::name(""),
                    datetime: expected::name(""),
                    radix: expected::number(10),
                },
                EntryExpectedRow {
                    decoded: expected::name(""),
                    key: expected::name("b"),
                    kind: expected::name("sequence-of-mappings"),
                    occurrence: expected::node(26),
                    ordinal: expected::number(1),
                    owner: expected::node(0),
                    file: expected::file(SHOWN),
                    span: expected::span((4, 3), (4, 4)),
                    text: expected::name(""),
                    boolean: false,
                    integer: expected::number(0),
                    float: expected::name(""),
                    datetime: expected::name(""),
                    radix: expected::number(0),
                },
                EntryExpectedRow {
                    decoded: expected::name(""),
                    key: expected::name("y"),
                    kind: expected::name("integer"),
                    occurrence: expected::node(31),
                    ordinal: expected::number(0),
                    owner: expected::node(23),
                    file: expected::file(SHOWN),
                    span: expected::span((5, 1), (5, 2)),
                    text: expected::name("3"),
                    boolean: false,
                    integer: expected::number(3),
                    float: expected::name(""),
                    datetime: expected::name(""),
                    radix: expected::number(10),
                },
            ]);
            Source::sample(b"a = 1\n[a]\nx = 2\n[[b]]\ny = 3\n", reference.rows)
        },
        expect: Expect::Value(3),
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
    contract::check_with(source, Entry::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<Entry>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    worker_measures_entry_dependencies();
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}

/// Each stage of a production fill must use the worker's recorder and leave storage independent.
fn worker_measures_entry_dependencies() {
    for (name, calls) in [
        ("toml.walk.finished", 1),
        (
            "ryo_toml::domain::walked_documents::service::FileViews.build",
            1,
        ),
        (
            "ryo_toml::domain::documents::service::DocumentReader.visit_document",
            19,
        ),
        (
            "ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows",
            21,
        ),
        ("ryo_toml::domain::model::service::ModelService.clear", 1),
        ("ryo_toml::domain::key_slots::service::SlotReset.clear", 1),
    ] {
        let point = PointProbe::new(name);
        let reader = reading::new(point.worker(), point.storage());
        let source = Source::fixture(
            "entry/input.toml",
            include_bytes!("../../../../../../tests/fixtures/relations/entry/input.toml"),
        );
        let count = contract::check_with(source, Entry::KINDS, |path, bytes| {
            point
                .verify_calls(calls, || reader.read_at::<Entry>(path, bytes))
                .expect("expected worker measurements for this entry dependency")
        });
        assert_eq!(count, 20);
    }
}
