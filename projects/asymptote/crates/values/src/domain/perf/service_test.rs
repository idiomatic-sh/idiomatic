//! What a run's measurements mean against the lock's perf records, and the verdict they give.

use super::service::{directions, judge, resolved, rewritten, threshold};
use super::types::{Measured, PerfOutcome, Spread, ToleranceKey};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::judgement::service::with_perf;
use crate::domain::judgement::types::Verdict;
use crate::domain::manifest::types::{
    Argv, Direction, Fix, Group, Output, Percent, Seconds, Target, Tool,
};
use crate::domain::operations::types::{
    BenchmarkName, MeasureName, Number, PerfKey, PerfRecord, Reason,
};
use crate::domain::violations::types::ToolId;
use std::collections::BTreeMap;

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// Lower-is-better without spread: over, at best, and under.
    LowerWithoutSpread,
    /// Lower-is-better spread bounds and malformed spread guard.
    LowerSpreadBounds,
    /// A median over the best by less than, equal to, or more than the tool's tolerance.
    ToleranceBounds,
    /// A median under the best, whatever the tolerance.
    UnderWithTolerance,
    /// A tolerance of another measure of the tool.
    ToleranceOfAnotherMeasure,
    /// Unseeded median, dropped record, and incomplete tool record.
    UnseededDroppedToolDown,
    /// What an improvement rewrites.
    Rewrite,
    /// The verdict of a pass with regression, improvement, or undetermined tool failure.
    Verdicts,
    /// The records a tool no longer reports.
    Gone,
    /// Higher-is-better: zero tolerance, within floor, at exact floor, and below floor.
    HigherFloorAndTolerance,
    /// Higher-is-better: improvement rewrites best upward and preserves direction.
    HigherImprovementAndRewrite,
    /// Higher-is-better: spread bounds (`lower_value`/`upper_value`) and malformed spread guard.
    HigherSpreadBounds,
    /// Higher-is-better: `best == 0.0`, `tolerance >= 100` clamping floor to `0.0`, and `directions(tools)`.
    HigherEdgeCases,
}

type Input = Question;
type Value = std::borrow::Cow<'static, str>;
type Failure = String;

const REGRESSED: &str = "regressed 1 unseeded 0 improved 0 resolved 0 held 0";
const IMPROVED: &str = "regressed 0 unseeded 0 improved 1 resolved 0 held 0";

const fn case(
    name: &'static str,
    input: fn() -> Input,
    expected: &'static str,
) -> Case<Input, Value, Failure> {
    Case {
        name: CaseName(name),
        word: Word::Succeeds,
        input,
        expect: Expect::Value(std::borrow::Cow::Borrowed(expected)),
    }
}

fn key(tool: &str, name: &str) -> PerfKey {
    PerfKey {
        tool: ToolId(tool.into()),
        benchmark: BenchmarkName("check".into()),
        measure: MeasureName(name.into()),
    }
}

/// The record of `wall-ms` of tool `bench`: best `best`.
fn record_best(best: f64) -> PerfRecord {
    PerfRecord {
        key: key("bench", "wall-ms"),
        best: Number(best),
        reasons: vec![Reason("seeded".into())],
    }
}

fn record() -> PerfRecord {
    record_best(100.0)
}

fn measured(value: f64) -> Measured {
    spread(value, Spread::Absent, Spread::Absent)
}

fn spread(value: f64, lower: Spread, upper: Spread) -> Measured {
    Measured {
        key: key("bench", "wall-ms"),
        value: Number(value),
        lower,
        upper,
    }
}

fn between(lower: f64, upper: f64) -> Measured {
    spread(
        f64::midpoint(lower, upper),
        Spread::Given(Number(lower)),
        Spread::Given(Number(upper)),
    )
}

fn policy_key() -> ToleranceKey {
    ToleranceKey {
        tool: ToolId("bench".into()),
        measure: MeasureName("wall-ms".into()),
    }
}

fn ran() -> Vec<ToolId> {
    vec![ToolId("bench".into())]
}

fn said(outcome: &PerfOutcome) -> String {
    format!(
        "regressed {} unseeded {} improved {} resolved {} held {}",
        outcome.regressed.len(),
        outcome.unseeded.len(),
        outcome.improved.len(),
        outcome.resolved.len(),
        outcome.held.0
    )
}

fn eval(item: Measured, best: f64, tol: u32, dir: Direction) -> PerfOutcome {
    let allowed = if tol == 0 {
        BTreeMap::new()
    } else {
        BTreeMap::from([(policy_key(), Percent(tol))])
    };
    let oriented = match dir {
        Direction::LowerIsBetter => BTreeMap::new(),
        Direction::HigherIsBetter => BTreeMap::from([(policy_key(), Direction::HigherIsBetter)]),
    };
    judge(&[item], &[record_best(best)], &ran(), &allowed, &oriented)
}

fn written(records: &[PerfRecord]) -> String {
    records
        .iter()
        .map(|rec| {
            format!(
                "{}/{} best {} {}",
                rec.key.tool.0, rec.key.measure.0, rec.best.0, rec.reasons[0].0
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

const CASES: &[Case<Input, Value, Failure>] = &[
    case(
        "lower_is_better_without_spread_judges_over_at_best_and_under",
        || Question::LowerWithoutSpread,
        "regressed 1 | held 1 | improved 1",
    ),
    case(
        "lower_is_better_spread_bounds_and_malformed_spread_guard",
        || Question::LowerSpreadBounds,
        "regressed 1 | held 1 | improved 1 | regressed 1",
    ),
    case(
        "tolerance_ceiling_holds_within_and_at_bound_and_regresses_beyond",
        || Question::ToleranceBounds,
        "held 1 | held 1 | regressed 1",
    ),
    case(
        "a_tolerance_does_not_stop_an_improvement",
        || Question::UnderWithTolerance,
        IMPROVED,
    ),
    case(
        "the_tolerance_of_another_measure_does_not_apply",
        || Question::ToleranceOfAnotherMeasure,
        REGRESSED,
    ),
    case(
        "unseeded_dropped_and_incomplete_tool_records",
        || Question::UnseededDroppedToolDown,
        "unseeded 1 | resolved 1 | resolved 0",
    ),
    case(
        "an_improvement_rewrites_the_best_and_keeps_the_rest",
        || Question::Rewrite,
        "bench/wall-ms best 70 seeded",
    ),
    case(
        "verdicts_reflect_regression_improvement_and_undetermined",
        || Question::Verdicts,
        "Changed | Pass | Undetermined",
    ),
    case(
        "the_records_a_tool_no_longer_reports_are_named",
        || Question::Gone,
        "1",
    ),
    case(
        "higher_is_better_floor_and_tolerance_bounds",
        || Question::HigherFloorAndTolerance,
        "regressed 1 | held 1 | held 1 | regressed 1",
    ),
    case(
        "higher_is_better_improves_and_rewrites_best_upward",
        || Question::HigherImprovementAndRewrite,
        "bench/wall-ms best 115 seeded",
    ),
    case(
        "higher_is_better_spread_bounds_and_malformed_spread_guard",
        || Question::HigherSpreadBounds,
        "regressed 1 | held 1 | improved 1 | regressed 1",
    ),
    case(
        "higher_is_better_zero_best_over_100_tolerance_and_directions",
        || Question::HigherEdgeCases,
        "held 1 | bench/wall-ms best 10 seeded | 0 0 held 1 held 1 | HigherIsBetter",
    ),
];

fn higher_floor_and_tolerance() -> String {
    let high = Direction::HigherIsBetter;
    let zero_tol = eval(measured(99.5), 100.0, 0, high);
    let within = eval(measured(96.0), 100.0, 5, high);
    let at = eval(measured(95.0), 100.0, 5, high);
    let beyond = eval(measured(94.5), 100.0, 5, high);
    assert_eq!(beyond.regressed[0].tolerance, Percent(5));
    assert_eq!(beyond.regressed[0].direction, high);
    format!(
        "regressed {} | held {} | held {} | regressed {}",
        zero_tol.regressed.len(),
        within.held.0,
        at.held.0,
        beyond.regressed.len()
    )
}

fn higher_spread_bounds() -> String {
    let high = Direction::HigherIsBetter;
    let reg = eval(between(85.0, 94.0), 100.0, 5, high);
    let held = eval(between(90.0, 98.0), 100.0, 5, high);
    let imp = eval(between(105.0, 115.0), 100.0, 5, high);
    let guard = eval(
        spread(
            50.0,
            Spread::Given(Number(110.0)),
            Spread::Given(Number(120.0)),
        ),
        100.0,
        0,
        high,
    );
    format!(
        "regressed {} | held {} | improved {} | regressed {}",
        reg.regressed.len(),
        held.held.0,
        imp.improved.len(),
        guard.regressed.len()
    )
}

fn higher_edge_cases() -> String {
    let high = Direction::HigherIsBetter;
    let at_zero = eval(measured(0.0), 0.0, 5, high);
    let from_zero = eval(measured(10.0), 0.0, 5, high);
    let f100 = threshold(Number(80.0), Percent(100), high).0;
    let f150 = threshold(Number(80.0), Percent(150), high).0;
    let h100 = eval(measured(0.0), 80.0, 100, high);
    let h150 = eval(measured(0.0), 80.0, 150, high);
    let key = ToleranceKey {
        tool: ToolId("cov".into()),
        measure: MeasureName("line-percent".into()),
    };
    let tools = [Tool {
        id: key.tool.clone(),
        target: Target::Always,
        run: Argv(Vec::new()),
        fix: Fix::Absent,
        output: Output::Bmf,
        groups: vec![Group("perf".into())],
        timeout: Seconds(60),
        tolerance: BTreeMap::new(),
        direction: BTreeMap::from([(key.measure.clone(), high)]),
        isolation: crate::domain::manifest::types::Isolation::Shared,
    }];
    let dir = directions(&tools).get(&key).copied().unwrap_or_default();
    format!(
        "held {} | {} | {f100} {f150} held {} held {} | {dir:?}",
        at_zero.held.0,
        written(&rewritten(&from_zero)),
        h100.held.0,
        h150.held.0
    )
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "every part's runner takes a subject that answers a Result, as `run` states it; these rows only succeed"
)]
fn subject(question: Input) -> Result<Value, Failure> {
    let low = Direction::LowerIsBetter;
    let high = Direction::HigherIsBetter;
    let text = match question {
        Question::LowerWithoutSpread => format!(
            "regressed {} | held {} | improved {}",
            eval(measured(100.5), 100.0, 0, low).regressed.len(),
            eval(measured(100.0), 100.0, 0, low).held.0,
            eval(measured(89.9), 100.0, 0, low).improved.len(),
        ),
        Question::LowerSpreadBounds => {
            let guard = spread(
                1000.0,
                Spread::Given(Number(1.0)),
                Spread::Given(Number(2.0)),
            );
            format!(
                "regressed {} | held {} | improved {} | regressed {}",
                eval(between(105.0, 115.0), 100.0, 0, low).regressed.len(),
                eval(between(90.0, 110.0), 100.0, 0, low).held.0,
                eval(between(80.0, 95.0), 100.0, 0, low).improved.len(),
                eval(guard, 100.0, 0, low).regressed.len(),
            )
        }
        Question::ToleranceBounds => {
            let within = eval(measured(104.0), 100.0, 5, low);
            let at = eval(measured(105.0), 100.0, 5, low);
            let beyond = eval(measured(105.5), 100.0, 5, low);
            assert_eq!(beyond.regressed[0].tolerance, Percent(5));
            assert_eq!(beyond.regressed[0].direction, low);
            format!(
                "held {} | held {} | regressed {}",
                within.held.0,
                at.held.0,
                beyond.regressed.len()
            )
        }
        Question::UnderWithTolerance => said(&eval(measured(89.9), 100.0, 5, low)),
        Question::ToleranceOfAnotherMeasure => said(&judge(
            &[measured(104.0)],
            &[record()],
            &ran(),
            &BTreeMap::from([(
                ToleranceKey {
                    tool: ToolId("bench".into()),
                    measure: MeasureName("cpu-ms".into()),
                },
                Percent(5),
            )]),
            &BTreeMap::new(),
        )),
        Question::UnseededDroppedToolDown => {
            let empty_tol = BTreeMap::new();
            let empty_dir = BTreeMap::new();
            format!(
                "unseeded {} | resolved {} | resolved {}",
                judge(&[measured(100.0)], &[], &ran(), &empty_tol, &empty_dir)
                    .unseeded
                    .len(),
                judge(&[], &[record()], &ran(), &empty_tol, &empty_dir)
                    .resolved
                    .len(),
                judge(&[], &[record()], &[], &empty_tol, &empty_dir)
                    .resolved
                    .len(),
            )
        }
        Question::Rewrite => written(&rewritten(&eval(measured(70.0), 100.0, 0, low))),
        Question::Verdicts => format!(
            "{:?} | {:?} | {:?}",
            with_perf(Verdict::Pass, &eval(measured(500.0), 100.0, 0, low)),
            with_perf(Verdict::Pass, &eval(measured(10.0), 100.0, 0, low)),
            with_perf(Verdict::Undetermined, &eval(measured(500.0), 100.0, 0, low))
        ),
        Question::Gone => resolved(&[], &[record()], &ran()).len().to_string(),
        Question::HigherFloorAndTolerance => higher_floor_and_tolerance(),
        Question::HigherImprovementAndRewrite => {
            let result = eval(measured(115.0), 100.0, 5, high);
            assert_eq!(result.improved[0].direction, high);
            written(&rewritten(&result))
        }
        Question::HigherSpreadBounds => higher_spread_bounds(),
        Question::HigherEdgeCases => higher_edge_cases(),
    };
    Ok(std::borrow::Cow::Owned(text))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
