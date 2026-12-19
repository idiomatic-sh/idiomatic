//! Unit tests for `query report` selectors, `RoundCountSchema` production filtering, and
//! session history formatting.
use super::types::{ReportAdapter, RoundTally, SessionReportBytes};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_table::table::types::Count;
use std::io::{Result as IoResult, Write};
use std::sync::{Arc, Mutex, PoisonError};
use tracing_subscriber::fmt::MakeWriter;

/// In-memory `MakeWriter` capturing formatted tracing events for assertions.
#[derive(Clone, Default)]
struct CapturedTracingLines(Arc<Mutex<Vec<u8>>>);

impl Write for CapturedTracingLines {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for CapturedTracingLines {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Runs `op` under a thread-local tracing subscriber and returns the captured UTF-8 log lines.
fn capture_tracing_lines(op: impl FnOnce()) -> Result<String, &'static str> {
    let captured = CapturedTracingLines::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_ansi(false)
        .without_time()
        .finish();
    tracing::subscriber::with_default(subscriber, op);
    let bytes = captured
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    String::from_utf8(bytes).map_err(|_err| "non-utf8 tracing output")
}

/// Evaluates `ReportAdapter::node_counters_event_with`, verifying both tracing payload and kit outcome.
fn eval_node_counters_event_with() -> Result<ReportOutcome, &'static str> {
    let tally = RoundTally {
        calls: Count::from(1_usize),
        step_runs: Count::from(7_usize),
        nodes_made: Count::from(19_usize),
        ..RoundTally::default()
    };
    let kit = ReportKit::default();
    let text = capture_tracing_lines(|| {
        ReportAdapter::node_counters_event_with(kit.clone()).round(&tally);
    })?;
    if !(text.contains("ryo::node_counters")
        && text.contains("runs=7")
        && text.contains("nodes=19"))
    {
        return Err("missing ryo::node_counters tracing event payload for instrumented sink");
    }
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
            let tally = RoundTally {
                calls: Count::from(1_usize),
                step_runs: Count::from(10_usize),
                nodes_made: Count::from(25_usize),
                ..RoundTally::default()
            };
            let text = capture_tracing_lines(|| {
                ReportAdapter::node_counters_event().round(&tally);
            })?;
            if !(text.contains("ryo::node_counters")
                && text.contains("runs=10")
                && text.contains("nodes=25")
                && text.contains("run"))
            {
                return Err("missing ryo::node_counters tracing event payload");
            }
            Ok(ReportOutcome::Accepted)
        }
        ReportChoice::NodeCountersEventWith => eval_node_counters_event_with(),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
