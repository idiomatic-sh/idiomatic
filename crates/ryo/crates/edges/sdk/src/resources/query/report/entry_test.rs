//! Unit tests for `query report` selectors and `CheckSessionLineReport` formatting.

use super::entry::{
    check_session_line, check_session_line_with, node_counters_event, node_counters_event_with, off,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use instrumentation::Off as InstrumentsOff;
use ryo_query::{RoundTally, SessionReportPort as _};

/// Report selector variant exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum ReportChoice {
    /// Selects `report::off()`.
    Off,
    /// Selects `report::check_session_line()`.
    CheckSessionLine,
    /// Selects `report::check_session_line_with(InstrumentsOff)`.
    CheckSessionLineWith,
    /// Selects `report::node_counters_event()`.
    NodeCountersEvent,
    /// Selects `report::node_counters_event_with(InstrumentsOff)`.
    NodeCountersEventWith,
}

/// Input type alias matching the `entry-test` template.
type Input = ReportChoice;
/// Output value type alias matching the `entry-test` template.
type Value = bool;
/// Failure type alias matching the `entry-test` template.
type Failure = &'static str;

/// Rows proving each report selector records and formats round tallies.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("off accepts a round tally without error"),
        word: Word::Succeeds,
        input: || ReportChoice::Off,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("check_session_line shares tallies across clones and writes summary lines"),
        word: Word::Succeeds,
        input: || ReportChoice::CheckSessionLine,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("check_session_line_with writes summary lines with injected kit"),
        word: Word::Succeeds,
        input: || ReportChoice::CheckSessionLineWith,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("node_counters_event accepts a round tally"),
        word: Word::Succeeds,
        input: || ReportChoice::NodeCountersEvent,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("node_counters_event_with accepts a round tally with injected kit"),
        word: Word::Succeeds,
        input: || ReportChoice::NodeCountersEventWith,
        expect: Expect::Value(true),
    },
];

/// Runs one report selector over a synthetic round tally.
fn subject(choice: ReportChoice) -> Result<bool, &'static str> {
    let tally = RoundTally::default();
    match choice {
        ReportChoice::Off => {
            off().round(&tally);
            Ok(true)
        }
        ReportChoice::CheckSessionLine => {
            let report = check_session_line();
            let sink = report.clone();
            sink.round(&tally);
            let mut out = Vec::new();
            report.write(&mut out).map_err(|_err| "write failed")?;
            let rendered = String::from_utf8(out).map_err(|_err| "utf8 failed")?;
            Ok(rendered.contains("CHECK_SESSION live"))
        }
        ReportChoice::CheckSessionLineWith => {
            let report = check_session_line_with(InstrumentsOff);
            report.round(&tally);
            let mut out = Vec::new();
            report.write(&mut out).map_err(|_err| "write failed")?;
            let rendered = String::from_utf8(out).map_err(|_err| "utf8 failed")?;
            Ok(rendered.contains("CHECK_SESSION live"))
        }
        ReportChoice::NodeCountersEvent => {
            node_counters_event().round(&tally);
            Ok(true)
        }
        ReportChoice::NodeCountersEventWith => {
            node_counters_event_with(InstrumentsOff).round(&tally);
            Ok(true)
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
