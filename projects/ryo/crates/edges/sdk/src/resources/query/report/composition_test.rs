//! Substitution through the production report binding.

use super::interface::ReportDelivery;
use super::interface::ReportEntryServicePort as _;
use super::types::RoundPolicy;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_query::{RoundTally, SessionReportOutboundPort};
use ryo_table::table::types::Count;
use std::sync::{Arc, Mutex, PoisonError};

/// Recording sink shared with the independently retained observer.
#[derive(Clone, Default)]
struct History(Arc<Mutex<Vec<RoundTally>>>);

impl SessionReportOutboundPort for History {
    fn round(&self, tally: &RoundTally) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tally.clone());
    }
}

/// Independent destinations and policy loaded into the production builder.
struct Fixture {
    /// Caller-selected destination.
    sink: History,
    /// Caller-selected handling of zero-call tallies.
    policy: RoundPolicy,
    /// History observed after reporting.
    observer: History,
    /// Tally submitted to the configured entry.
    tally: RoundTally,
    /// Expected contents of the observed history.
    expected: Vec<RoundTally>,
}

type Input = Fixture;
type Value = ReportDelivery;
type Failure = &'static str;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("all-round policy delivers an empty round"),
        word: Word::Succeeds,
        input: || {
            let observer = History::default();
            Fixture {
                sink: observer.clone(),
                policy: RoundPolicy::All,
                observer,
                tally: RoundTally::default(),
                expected: vec![RoundTally::default()],
            }
        },
        expect: Expect::Value(ReportDelivery::Forwarded),
    },
    Case {
        name: CaseName("session policy filters the same empty round"),
        word: Word::Succeeds,
        input: || {
            let observer = History::default();
            Fixture {
                sink: observer.clone(),
                policy: RoundPolicy::NonEmpty,
                observer,
                tally: RoundTally::default(),
                expected: vec![],
            }
        },
        expect: Expect::Value(ReportDelivery::Filtered),
    },
    Case {
        name: CaseName("a nonempty tally reaches the selected history once"),
        word: Word::Succeeds,
        input: || {
            let observer = History::default();
            Fixture {
                sink: observer.clone(),
                policy: RoundPolicy::NonEmpty,
                observer,
                tally: RoundTally {
                    calls: Count::from(5_usize),
                    ..RoundTally::default()
                },
                expected: vec![RoundTally {
                    calls: Count::from(5_usize),
                    ..RoundTally::default()
                }],
            }
        },
        expect: Expect::Value(ReportDelivery::Forwarded),
    },
    Case {
        name: CaseName("replacing the sink leaves the original history untouched"),
        word: Word::Succeeds,
        input: || Fixture {
            sink: History::default(),
            policy: RoundPolicy::NonEmpty,
            observer: History::default(),
            tally: RoundTally {
                calls: Count::from(5_usize),
                ..RoundTally::default()
            },
            expected: vec![],
        },
        expect: Expect::Value(ReportDelivery::Forwarded),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let selected = input.sink.clone();
    let entry = super::composition::build(input.sink, input.policy);
    let delivery = entry.report(&input.tally);
    assert_eq!(
        *input
            .observer
            .0
            .lock()
            .map_err(|_err| "observer poisoned")?,
        input.expected
    );
    let observed = selected.0.lock().map_err(|_err| "sink poisoned")?;
    match delivery {
        ReportDelivery::Forwarded => assert_eq!(*observed, [input.tally]),
        ReportDelivery::Filtered => assert!(observed.is_empty()),
    }
    Ok(delivery)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
