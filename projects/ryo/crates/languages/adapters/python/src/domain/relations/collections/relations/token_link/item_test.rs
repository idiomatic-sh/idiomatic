//! Check `token_link` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::{contracts, relations};
use ryo_language::Missing;
use ryo_language::TokenLink;
use ryo_language::connection::types::PartialOrigin;
use ryo_language::connection::types::PartialRows;
use ryo_replay::{KeySlot, PointProbe};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("token_link_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!("../../../../../../tests/fixtures/relations/token_link/input.py"),
                )],
                relations::named("token_link"),
            )
        },
        expect: Expect::Value(16),
    },
    Case {
        name: CaseName("unclosed_delimiter_reports_missing_links"),
        word: Word::Succeeds,
        input: || {
            Source::Partial(
                "(",
                PartialRows {
                    origin: PartialOrigin::Unspecified,
                    cause: "python-token-link-incomplete".to_owned().into(),
                    missing: Missing::Any,
                },
            )
        },
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::token_link::item::",
        stringify!(TokenLinkItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check_keys::<TokenLink>(&source, |path, text, key, position| {
        let slot = KeySlot::new(position.ordinal, position.count).expect("catalog key slot");
        point
            .verify_keyed_once(slot, || reader.keyed::<TokenLink>(path, text, key))
            .expect("one worker keyed fill")
    });
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<TokenLink>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
