//! Unit tests for `query report` selectors, `RoundCountSchema` production filtering, and
//! session history formatting.
use super::types::{ReportAdapter, RoundTally, SessionReportBytes};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_table::table::types::Count;
use std::sync::{Arc, Mutex, PoisonError};

/// Local recording kit verifying session report points and outcomes.
#[derive(Clone, Default)]
struct ReportKit {
    /// Recorded `(point, outcome)` pairs.
    outcomes: Arc<Mutex<Vec<(String, String)>>>,
}

impl Instruments for ReportKit {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((
                String::from(<&str>::from(point)),
                String::from(<&str>::from(outcome)),
            ));
    }
}

/// Report selector scenario exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum ReportChoice {
    /// Selects `ReportAdapter::off()`.
    Off,
    /// Selects `ReportAdapter::check_session_line()` with a 1-call round tally.
    CheckSessionLine,
    /// Selects `ReportAdapter::check_session_line()` with a 0-call tally (ignored by `RoundCountSchema`).
    CheckSessionLineSkipsEmptyRound,
    /// Selects `ReportAdapter::check_session_line_with(kit)`.
    CheckSessionLineWith,
    /// Selects `ReportAdapter::node_counters_event()`.
    NodeCountersEvent,
    /// Selects `ReportAdapter::node_counters_event_with(kit)` verifying the `"emitted"` outcome.
    NodeCountersEventWith,
}

/// Structured observation returned by each `query report` test scenario.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ReportOutcome {
    /// Silent or uninstrumented sink accepted the round tally cleanly.
    Accepted,
    /// `CHECK_SESSION live` line contained the expected `calls=` count and recorded outcome.
    SessionLine {
        /// Whether `CHECK_SESSION live` appeared in the formatted output.
        has_live_header: bool,
        /// Whether `calls=1` appeared in the formatted output.
        has_expected_calls: bool,
        /// Recorded outcome on the injected kit (when instrumented).
        outcome: Option<&'static str>,
    },
    /// Node counters event emitted with exact point and outcome.
    NodeEvent {
        /// Exact `(point, outcome)` recorded on the kit.
        recorded: Option<(&'static str, &'static str)>,
    },
}

/// Input type alias matching the `entry-test` template.
type Input = ReportChoice;
/// Output value type alias matching the `entry-test` template.
type Value = ReportOutcome;
/// Failure type alias matching the `entry-test` template.
type Failure = &'static str;

/// Rows proving each report selector records, filters, and formats round tallies.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("off accepts a round tally without error"),
        word: Word::Succeeds,
        input: || ReportChoice::Off,
        expect: Expect::Value(ReportOutcome::Accepted),
    },
    Case {
        name: CaseName("check_session_line shares tallies across clones and writes summary lines"),
        word: Word::Succeeds,
        input: || ReportChoice::CheckSessionLine,
        expect: Expect::Value(ReportOutcome::SessionLine {
            has_live_header: true,
            has_expected_calls: true,
            outcome: None,
        }),
    },
    Case {
        name: CaseName("check_session_line skips zero-call empty rounds via RoundCountSchema"),
        word: Word::Succeeds,
        input: || ReportChoice::CheckSessionLineSkipsEmptyRound,
        expect: Expect::Value(ReportOutcome::SessionLine {
            has_live_header: true,
            has_expected_calls: false,
            outcome: None,
        }),
    },
    Case {
        name: CaseName("check_session_line_with writes summary lines and records kit outcome"),
        word: Word::Succeeds,
        input: || ReportChoice::CheckSessionLineWith,
        expect: Expect::Value(ReportOutcome::SessionLine {
            has_live_header: true,
            has_expected_calls: true,
            outcome: Some("recorded"),
        }),
    },
    Case {
        name: CaseName("node_counters_event accepts a round tally"),
        word: Word::Succeeds,
        input: || ReportChoice::NodeCountersEvent,
        expect: Expect::Value(ReportOutcome::Accepted),
    },
    Case {
        name: CaseName("node_counters_event_with emits exact session_report.round outcome"),
        word: Word::Succeeds,
        input: || ReportChoice::NodeCountersEventWith,
        expect: Expect::Value(ReportOutcome::NodeEvent {
            recorded: Some(("session_report.round", "emitted")),
        }),
    },
];

/// Runs one report selector over a synthetic round tally.
fn subject(choice: ReportChoice) -> Result<ReportOutcome, &'static str> {
    let one_call = RoundTally {
        calls: Count::from(1_usize),
        requests: Count::from(1_usize),
        ..RoundTally::default()
    };
    match choice {
        ReportChoice::Off => {
            ReportAdapter::off().round(&one_call);
            Ok(ReportOutcome::Accepted)
        }
        ReportChoice::CheckSessionLine => {
            let report = ReportAdapter::check_session_line();
            let sink = report.clone();
            sink.round(&one_call);
            let mut out = SessionReportBytes::default();
            report.write(&mut out).map_err(|_err| "write failed")?;
            let rendered = String::from_utf8(out.0).map_err(|_err| "utf8 failed")?;
            Ok(ReportOutcome::SessionLine {
                has_live_header: rendered.contains("CHECK_SESSION live"),
                has_expected_calls: rendered.contains("calls=1"),
                outcome: None,
            })
        }
        ReportChoice::CheckSessionLineSkipsEmptyRound => {
            let report = ReportAdapter::check_session_line();
            report.round(&RoundTally::default());
            let mut out = SessionReportBytes::default();
            report.write(&mut out).map_err(|_err| "write failed")?;
            let rendered = String::from_utf8(out.0).map_err(|_err| "utf8 failed")?;
            Ok(ReportOutcome::SessionLine {
                has_live_header: rendered.contains("CHECK_SESSION live"),
                has_expected_calls: rendered.contains("calls=1"),
                outcome: None,
            })
        }
        ReportChoice::CheckSessionLineWith => {
            let kit = ReportKit::default();
            let report = ReportAdapter::check_session_line_with(kit.clone());
            report.round(&one_call);
            let mut out = SessionReportBytes::default();
            report
                .into_writer()
                .write(&mut out)
                .map_err(|_err| "write failed")?;
            let rendered = String::from_utf8(out.0).map_err(|_err| "utf8 failed")?;
            let outcome = match kit
                .outcomes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .first()
                .map(|(_, label)| label.as_str())
            {
                Some("recorded") => Some("recorded"),
                Some(_) => return Err("unexpected session report outcome"),
                None => None,
            };
            Ok(ReportOutcome::SessionLine {
                has_live_header: rendered.contains("CHECK_SESSION live"),
                has_expected_calls: rendered.contains("calls=1"),
                outcome,
            })
        }
        ReportChoice::NodeCountersEvent => {
            ReportAdapter::node_counters_event().round(&one_call);
            Ok(ReportOutcome::Accepted)
        }
        ReportChoice::NodeCountersEventWith => {
            let kit = ReportKit::default();
            ReportAdapter::node_counters_event_with(kit.clone()).round(&one_call);
            let outcomes = kit
                .outcomes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let recorded = match outcomes.as_slice() {
                [(pt, out)] if pt == "session_report.round" && out == "emitted" => {
                    Some(("session_report.round", "emitted"))
                }
                _ => None,
            };
            Ok(ReportOutcome::NodeEvent { recorded })
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
