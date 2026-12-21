//! The perf records `up` writes: a median with no record seeds one, a run over its record's best raises the best and
//! appends the reason, and nothing else is written.

use super::service::seeding;
use crate::cases::{Case, CaseName, Expect, Word, run};
use asymptote_values::domain::manifest::types::{Direction, Percent};
use asymptote_values::domain::operations::types::Reason;
use asymptote_values::domain::operations::types::{
    BenchmarkName, MeasureName, Number, PerfKey, PerfRecord,
};
use asymptote_values::domain::perf::service;
use asymptote_values::domain::perf::types::{Measured, Spread, ToleranceKey};
use asymptote_values::domain::violations::types::ToolId;
use std::collections::BTreeMap;

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    InvalidNumbers,
    /// A median with no record.
    Seed,
    /// A median over its record's best, with no spread.
    Raise,
    /// A spread whose low end is over the record's best.
    RaiseBySpread,
    /// A spread whose low end is under the record's best.
    LeaveSpreadHolding,
    /// A median at its best.
    LeaveHeld,
    /// A median under its best.
    LeaveUnder,
    /// A tool that is not named.
    LeaveOtherTool,
    /// A tool that is named, among others.
    NamedTool,
    /// A median over the best by less than the measure's tolerance.
    LeaveWithinTolerance,
    /// A median over the best by more than the measure's tolerance.
    RaiseBeyondTolerance,
    /// Higher-is-better: a median below its floor accepts the new lower median.
    HigherAcceptBeyondFloor,
    /// Higher-is-better: a spread whose upper bound is below the floor accepts the lower median.
    HigherAcceptBySpread,
    /// Higher-is-better: a median within its tolerance floor is left untouched.
    HigherLeaveWithinFloor,
    /// Higher-is-better: a spread straddling the floor is left untouched.
    HigherLeaveSpreadHolding,
    /// Higher-is-better: a median above best (improvement) is left untouched by `up`.
    HigherLeaveImproved,
}

type Input = Question;
type Value = std::borrow::Cow<'static, str>;
type Failure = String;

/// The record of `wall-ms` of tool `bench`: best 100.
fn record() -> PerfRecord {
    PerfRecord {
        key: PerfKey {
            tool: ToolId("bench".into()),
            benchmark: BenchmarkName("check".into()),
            measure: MeasureName("wall-ms".into()),
        },
        best: Number(100.0),
        reasons: vec![Reason("seeded".into())],
    }
}

fn measured(tool: &str, value: f64) -> Measured {
    spread(tool, value, Spread::Absent, Spread::Absent)
}

/// `value` of `wall-ms` of `tool`, reported with the bounds `lower` and `upper`.
fn spread(tool: &str, value: f64, lower: Spread, upper: Spread) -> Measured {
    Measured {
        key: PerfKey {
            tool: ToolId(tool.into()),
            benchmark: BenchmarkName("check".into()),
            measure: MeasureName("wall-ms".into()),
        },
        value: Number(value),
        lower,
        upper,
    }
}

/// What `up` writes, `tool/measure best reasons`, joined.
fn written(values: &[Measured], records: &[PerfRecord], tools: &[&str]) -> String {
    written_with(values, records, tools, &BTreeMap::new(), &BTreeMap::new())
}

/// `bench`'s `wall-ms` allowed 5% tolerance.
fn five_percent() -> BTreeMap<ToleranceKey, Percent> {
    BTreeMap::from([(
        ToleranceKey {
            tool: ToolId("bench".into()),
            measure: MeasureName("wall-ms".into()),
        },
        Percent(5),
    )])
}

/// `bench`'s `wall-ms` configured as higher-is-better.
fn higher() -> BTreeMap<ToleranceKey, Direction> {
    BTreeMap::from([(
        ToleranceKey {
            tool: ToolId("bench".into()),
            measure: MeasureName("wall-ms".into()),
        },
        Direction::HigherIsBetter,
    )])
}

/// What `up` writes when `allowed` and `oriented` are the tolerance and direction the manifest states.
fn written_with(
    values: &[Measured],
    records: &[PerfRecord],
    tools: &[&str],
    allowed: &BTreeMap<ToleranceKey, Percent>,
    oriented: &BTreeMap<ToleranceKey, Direction>,
) -> String {
    let tools: Vec<ToolId> = tools.iter().map(|tool| ToolId((*tool).into())).collect();
    seeding(
        values,
        records,
        &tools,
        allowed,
        oriented,
        &Reason("why".into()),
    )
    .iter()
    .map(|record| {
        format!(
            "{}/{} best {} {}",
            record.key.tool.0,
            record.key.measure.0,
            record.best.0,
            record
                .reasons
                .iter()
                .map(|reason| &*reason.0)
                .collect::<Vec<_>>()
                .join(",")
        )
    })
    .collect::<Vec<_>>()
    .join("; ")
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("nonfinite_or_negative_values_and_bounds_never_hold_or_seed"),
        word: Word::Succeeds,
        input: || Question::InvalidNumbers,
        expect: Expect::Value(std::borrow::Cow::Borrowed("refused")),
    },
    Case {
        name: CaseName("a_median_with_no_record_is_seeded_with_the_reason"),
        word: Word::Succeeds,
        input: || Question::Seed,
        expect: Expect::Value(std::borrow::Cow::Borrowed("bench/wall-ms best 120 why")),
    },
    Case {
        name: CaseName("a_median_over_the_best_raises_it_and_appends_the_reason"),
        word: Word::Succeeds,
        input: || Question::Raise,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "bench/wall-ms best 120 seeded,why",
        )),
    },
    Case {
        name: CaseName("a_spread_with_its_low_end_over_the_best_raises_it_to_the_median"),
        word: Word::Succeeds,
        input: || Question::RaiseBySpread,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "bench/wall-ms best 120 seeded,why",
        )),
    },
    Case {
        name: CaseName("a_spread_that_holds_the_best_writes_nothing"),
        word: Word::Succeeds,
        input: || Question::LeaveSpreadHolding,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("a_median_at_its_best_writes_nothing"),
        word: Word::Succeeds,
        input: || Question::LeaveHeld,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("a_median_under_its_best_writes_nothing"),
        word: Word::Succeeds,
        input: || Question::LeaveUnder,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("the_medians_of_a_tool_not_named_are_left_alone"),
        word: Word::Succeeds,
        input: || Question::LeaveOtherTool,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("the_medians_of_a_tool_named_are_written_and_the_others_are_not"),
        word: Word::Succeeds,
        input: || Question::NamedTool,
        expect: Expect::Value(std::borrow::Cow::Borrowed("bench/wall-ms best 120 why")),
    },
    Case {
        name: CaseName("a_median_a_check_holds_within_its_tolerance_is_not_raised"),
        word: Word::Succeeds,
        input: || Question::LeaveWithinTolerance,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("a_median_over_the_best_by_more_than_its_tolerance_raises_it"),
        word: Word::Succeeds,
        input: || Question::RaiseBeyondTolerance,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "bench/wall-ms best 106 seeded,why",
        )),
    },
    Case {
        name: CaseName("higher_is_better_regressed_below_floor_accepts_lower_median"),
        word: Word::Succeeds,
        input: || Question::HigherAcceptBeyondFloor,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "bench/wall-ms best 90 seeded,why",
        )),
    },
    Case {
        name: CaseName("higher_is_better_spread_below_floor_accepts_lower_median"),
        word: Word::Succeeds,
        input: || Question::HigherAcceptBySpread,
        expect: Expect::Value(std::borrow::Cow::Borrowed(
            "bench/wall-ms best 90 seeded,why",
        )),
    },
    Case {
        name: CaseName("higher_is_better_within_floor_writes_nothing"),
        word: Word::Succeeds,
        input: || Question::HigherLeaveWithinFloor,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("higher_is_better_spread_holding_floor_writes_nothing"),
        word: Word::Succeeds,
        input: || Question::HigherLeaveSpreadHolding,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
    Case {
        name: CaseName("higher_is_better_improved_above_best_writes_nothing"),
        word: Word::Succeeds,
        input: || Question::HigherLeaveImproved,
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
];

#[expect(
    clippy::unnecessary_wraps,
    reason = "every part's runner takes a subject that answers a Result, as `run` states it; these rows only succeed"
)]
fn subject(question: Input) -> Result<Value, Failure> {
    let text = match question {
        Question::InvalidNumbers => {
            invalid_numbers();
            "refused".to_owned()
        }
        Question::Seed => written(&[measured("bench", 120.0)], &[], &[]),
        Question::Raise => written(&[measured("bench", 120.0)], &[record()], &["bench"]),
        Question::RaiseBySpread => written(
            &[spread(
                "bench",
                120.0,
                Spread::Given(Number(110.0)),
                Spread::Given(Number(130.0)),
            )],
            &[record()],
            &[],
        ),
        Question::LeaveSpreadHolding => written(
            &[spread(
                "bench",
                120.0,
                Spread::Given(Number(90.0)),
                Spread::Given(Number(150.0)),
            )],
            &[record()],
            &[],
        ),
        Question::LeaveHeld => written(&[measured("bench", 100.0)], &[record()], &[]),
        Question::LeaveUnder => written(&[measured("bench", 50.0)], &[record()], &[]),
        Question::LeaveOtherTool => written(&[measured("bench", 120.0)], &[], &["other"]),
        Question::NamedTool => written(
            &[measured("bench", 120.0), measured("other", 120.0)],
            &[],
            &["bench"],
        ),
        Question::LeaveWithinTolerance => written_with(
            &[measured("bench", 104.0)],
            &[record()],
            &[],
            &five_percent(),
            &BTreeMap::new(),
        ),
        Question::RaiseBeyondTolerance => written_with(
            &[measured("bench", 106.0)],
            &[record()],
            &[],
            &five_percent(),
            &BTreeMap::new(),
        ),
        Question::HigherAcceptBeyondFloor => written_with(
            &[measured("bench", 90.0)],
            &[record()],
            &["bench"],
            &five_percent(),
            &higher(),
        ),
        Question::HigherAcceptBySpread => written_with(
            &[spread(
                "bench",
                90.0,
                Spread::Given(Number(86.0)),
                Spread::Given(Number(94.0)),
            )],
            &[record()],
            &[],
            &five_percent(),
            &higher(),
        ),
        Question::HigherLeaveWithinFloor => written_with(
            &[measured("bench", 96.0)],
            &[record()],
            &[],
            &five_percent(),
            &higher(),
        ),
        Question::HigherLeaveSpreadHolding => written_with(
            &[spread(
                "bench",
                90.0,
                Spread::Given(Number(86.0)),
                Spread::Given(Number(96.0)),
            )],
            &[record()],
            &[],
            &five_percent(),
            &higher(),
        ),
        Question::HigherLeaveImproved => written_with(
            &[measured("bench", 120.0)],
            &[record()],
            &[],
            &five_percent(),
            &higher(),
        ),
    };
    Ok(std::borrow::Cow::Owned(text))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

fn invalid_numbers() {
    for oriented in [higher(), BTreeMap::new()] {
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -f64::from_bits(1),
        ] {
            let bound = Spread::Given(Number(bad));
            for sample in [
                measured("bench", bad),
                spread("bench", 100.0, bound, Spread::Absent),
                spread("bench", 100.0, Spread::Absent, bound),
            ] {
                let values = std::slice::from_ref(&sample);
                let outcome = service::judge(values, &[record()], &[], &five_percent(), &oriented);
                assert_eq!(
                    outcome.regressed.len(),
                    1,
                    "invalid measurement {sample:?} {oriented:?}"
                );
                for records in [[record()].as_slice(), &[]] {
                    assert!(
                        written_with(values, records, &[], &five_percent(), &oriented).is_empty(),
                        "up must refuse {sample:?}"
                    );
                }
            }
        }
    }
}
