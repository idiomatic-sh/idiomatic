//! Check sharing and isolation of opened session histories across cloned vs independent handles.
use super::super::types::{ReportAdapter, RoundTally, SessionReportBytes};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_table::table::types::Count;

/// Which opened session handle to inspect after recording the test tally.
#[derive(Clone, Copy)]
enum History {
    /// Clone sharing the same bounded session history as the submitted sink.
    Shared,
    /// Independently opened session history that received no tallies.
    Independent,
}

type Input = History;
type Value = usize;
type Failure = &'static str;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a cloned connection sees the submitted tally"),
        word: Word::Succeeds,
        input: || History::Shared,
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("an independently opened connection remains empty"),
        word: Word::Succeeds,
        input: || History::Independent,
        expect: Expect::Value(0),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let connected = ReportAdapter::check_session_line();
    let viewer = match input {
        History::Shared => connected.clone().into_writer(),
        History::Independent => ReportAdapter::check_session_line().into_writer(),
    };
    connected.round(&RoundTally {
        calls: Count::from(7_usize),
        ..RoundTally::default()
    });
    let mut bytes = SessionReportBytes::default();
    viewer.write(&mut bytes).map_err(|_err| "write")?;
    std::str::from_utf8(&bytes.0)
        .map_err(|_err| "utf8")?
        .split_whitespace()
        .find_map(|field| field.strip_prefix("calls="))
        .ok_or("missing calls")?
        .parse()
        .map_err(|_err| "invalid count")
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
