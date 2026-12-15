//! Check sharing and isolation of opened session histories.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_query::{RoundTally, SessionReportOutboundPort as _};
use ryo_table::table::types::Count;

/// Which connection to inspect after recording the test tally.
#[derive(Clone, Copy)]
enum History {
    /// Clone of the connected buffer.
    Shared,
    /// A different opened buffer.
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
    let connected = super::connect().into_session_line();
    let viewer = match input {
        History::Shared => connected.clone(),
        History::Independent => super::connect().into_session_line(),
    };
    let sink =
        ryo_query::outbound::session_report::factory::check_session_line(connected.inner(), Off);
    sink.round(&RoundTally {
        calls: Count::from(7_usize),
        ..RoundTally::default()
    });
    let mut bytes = Vec::new();
    viewer.write(&mut bytes).map_err(|_err| "write")?;
    std::str::from_utf8(&bytes)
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
