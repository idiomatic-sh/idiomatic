//! Check session-history formatting and bounded retention of opened report connections.
use super::super::types::RoundTally;
use super::SessionHistory;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_table::table::types::Count;

/// Which history buffer to inspect after recording the test tally.
#[derive(Clone, Copy)]
enum History {
    /// Buffer that received the submitted tally.
    Recorded,
    /// Independent empty buffer.
    Independent,
}

type Input = History;
type Value = usize;
type Failure = &'static str;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a recorded history reports the submitted call count"),
        word: Word::Succeeds,
        input: || History::Recorded,
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("an independent empty history reports zero calls"),
        word: Word::Succeeds,
        input: || History::Independent,
        expect: Expect::Value(0),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let conn = super::connect();
    let mut recorded = SessionHistory::default();
    super::push_tally(
        &mut recorded,
        conn.capacity,
        &RoundTally {
            calls: Count::from(7_usize),
            ..RoundTally::default()
        },
    );
    let empty = SessionHistory::default();
    let target = match input {
        History::Recorded => &recorded,
        History::Independent => &empty,
    };
    let bytes = super::format_session_lines(target);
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
