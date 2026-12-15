//! The `globset` adapter of the matching port: the port's contract rows run through it, then the cases specific to it.

use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::paths::types::EntryName;
use crate::domain::paths::types::Matching;
use crate::domain::rust_targets::types::Pattern;
use crate::fixtures::contract::QuietKit;
use crate::outbound::pattern_matching::errors::PatternMatchingError;
use crate::outbound::pattern_matching::fixtures::contract::check;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort as _;

/// The pattern, and the path it is tried on.
type Input = (&'static str, &'static str);
/// Whether the path matches.
type Value = Matching;
type Failure = PatternMatchingError;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_question_mark_stands_for_one_character"),
        word: Word::Succeeds,
        input: || ("crates/co?e", "crates/core"),
        expect: Expect::Value(Matching::Matches),
    },
    Case {
        name: CaseName("a_class_stands_for_one_of_its_characters"),
        word: Word::Succeeds,
        input: || ("crates/[cd]ore", "crates/core"),
        expect: Expect::Value(Matching::Matches),
    },
    Case {
        name: CaseName("a_class_that_is_not_closed_is_refused"),
        word: Word::Refuses,
        input: || ("crates/[c", "crates/core"),
        expect: Expect::Refusal(|error| {
            selects(Matched(
                matches!(error, PatternMatchingError::Invalid { pattern, reason }
                if &*pattern.0 == "crates/[c" && &*reason.0 == "unclosed character class; missing ']'"),
            ))
        }),
    },
];

fn subject((pattern, text): Input) -> Result<Value, Failure> {
    super::factory::new(QuietKit).matches(&Pattern(pattern.into()), &EntryName(text.into()))
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    run(CASES, Word::Succeeds, subject);
    let wiring = [Case {
        name: CaseName("factory_uses_the_callers_recorder"),
        word: Word::Succeeds,
        input: || {
            ryo_replay::PointProbe::new(
                "ryo_rust::outbound::pattern_matching::adapters::globset::adapter::PatternMatchingGlobsetAdapter.match_batch",
            )
        },
        expect: Expect::Value(vec![Matching::Matches, Matching::Differs]),
    }];
    run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(factory_uses_the_callers_recorder(&input))
    });
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

fn factory_uses_the_callers_recorder(point: &ryo_replay::PointProbe) -> Vec<Matching> {
    let adapter = super::factory::new(point.worker());
    let answer = point
        .verify_once(|| {
            adapter.match_batch(
                &Pattern("lib/*".into()),
                &[&EntryName("lib/a".into()), &EntryName("lib/a/b".into())],
            )
        })
        .expect("one measured match_batch");
    answer.expect("valid glob")
}
