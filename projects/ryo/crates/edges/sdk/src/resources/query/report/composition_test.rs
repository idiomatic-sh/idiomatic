//! Substitution through the production report binding.
use super::interface::{ReportDelivery, ReportEntryServicePort as _};
use super::types::{ReportSinkSpec, RoundPolicy, RoundTally};
use crate::cases::{Case, CaseName, Expect, Word};
use instrumentation::recording::Recorder;
use ryo_table::table::types::Count;

/// Independent sink mode, round filter, and recorder loaded into the production builder.
struct Fixture {
    /// Caller-selected reporting mode.
    spec: ReportSinkSpec,
    /// Caller-selected handling of zero-call tallies.
    policy: RoundPolicy,
    /// Measurement kit supplied to the report entry.
    instruments: Recorder,
    /// Tally submitted to the configured entry.
    tally: RoundTally,
    /// Expected number of `session_report.round` invocations recorded on `instruments`.
    expected_round_calls: u64,
    /// Expected `calls=` count observed in the formatted session line.
    expected_calls: usize,
}

type Input = Fixture;
type Value = ReportDelivery;
type Failure = &'static str;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("all-round policy delivers an empty round"),
        word: Word::Succeeds,
        input: || Fixture {
            spec: ReportSinkSpec::SessionLine {
                capacity: Count::from(8_usize),
            },
            policy: RoundPolicy::All,
            instruments: Recorder::default(),
            tally: RoundTally::default(),
            expected_round_calls: 1_u64,
            expected_calls: 0_usize,
        },
        expect: Expect::Value(ReportDelivery::Forwarded),
    },
    Case {
        name: CaseName("session policy filters the same empty round"),
        word: Word::Succeeds,
        input: || Fixture {
            spec: ReportSinkSpec::SessionLine {
                capacity: Count::from(8_usize),
            },
            policy: RoundPolicy::NonEmpty,
            instruments: Recorder::default(),
            tally: RoundTally::default(),
            expected_round_calls: 0_u64,
            expected_calls: 0_usize,
        },
        expect: Expect::Value(ReportDelivery::Filtered),
    },
    Case {
        name: CaseName("a nonempty tally reaches the selected session line history once"),
        word: Word::Succeeds,
        input: || Fixture {
            spec: ReportSinkSpec::SessionLine {
                capacity: Count::from(8_usize),
            },
            policy: RoundPolicy::NonEmpty,
            instruments: Recorder::default(),
            tally: RoundTally {
                calls: Count::from(5_usize),
                ..RoundTally::default()
            },
            expected_round_calls: 1_u64,
            expected_calls: 5_usize,
        },
        expect: Expect::Value(ReportDelivery::Forwarded),
    },
    Case {
        name: CaseName("replacing session line with off leaves session history empty"),
        word: Word::Succeeds,
        input: || Fixture {
            spec: ReportSinkSpec::Off,
            policy: RoundPolicy::NonEmpty,
            instruments: Recorder::default(),
            tally: RoundTally {
                calls: Count::from(5_usize),
                ..RoundTally::default()
            },
            expected_round_calls: 1_u64,
            expected_calls: 0_usize,
        },
        expect: Expect::Value(ReportDelivery::Forwarded),
    },
];

fn subject(fixture: Input) -> Result<Value, Failure> {
    let recorder = fixture.instruments.clone();
    let entry = super::composition::build(fixture.spec, fixture.policy, fixture.instruments);
    let delivery = entry.report(&fixture.tally);
    let observed_round_calls: u64 = recorder
        .snapshot()
        .map_err(|_err| "unbalanced spans")?
        .threads
        .values()
        .filter_map(|thread| thread.points.get("session_report.round"))
        .map(|point| point.calls)
        .sum();
    if observed_round_calls != fixture.expected_round_calls {
        return Err("observed session_report.round call count did not match expected");
    }
    let bytes = entry.render_lines();
    let observed_calls: usize = std::str::from_utf8(&bytes.0)
        .map_err(|_err| "utf8")?
        .split_whitespace()
        .find_map(|field| field.strip_prefix("calls="))
        .ok_or("missing calls")?
        .parse()
        .map_err(|_err| "invalid count")?;
    if observed_calls != fixture.expected_calls {
        return Err("observed session line calls did not match expected");
    }
    Ok(delivery)
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}
