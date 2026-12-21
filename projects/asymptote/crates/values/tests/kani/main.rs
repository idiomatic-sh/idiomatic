//! Bounded proofs over a single measure and operation graphs of two or three nodes.
#![cfg(kani)]

use std::collections::BTreeMap;

use asymptote_values::domain::manifest::types::{Direction, Percent};
use asymptote_values::domain::operations::types::{Number, PerfKey, PerfRecord, Reason};
use asymptote_values::domain::perf::service as perf;
use asymptote_values::domain::perf::types::{Holding, Measured, Spread, ToleranceKey};

mod graphs;

fn direction() -> Direction {
    if kani::any() {
        Direction::HigherIsBetter
    } else {
        Direction::LowerIsBetter
    }
}

// Integer-valued samples keep the floating-point model small. Percentages still
// produce fractional thresholds and exercise both sides of the 100% cutoff.
fn sample() -> Number {
    Number(f64::from(kani::any::<u8>()))
}

fn record(best: Number) -> PerfRecord {
    PerfRecord {
        key: PerfKey {
            tool: Default::default(),
            benchmark: Default::default(),
            measure: Default::default(),
        },
        best,
        reasons: vec![Reason("r".into())],
    }
}

#[kani::proof]
fn tightening_tolerance_never_relaxes_the_limit() {
    floor_saturates_at_zero();
    let best = sample();
    let direction = direction();
    let a = kani::any::<u8>();
    let b = kani::any::<u8>();
    let limit = |percent: u8| perf::threshold(best, Percent(u32::from(percent)), direction).0;
    let tight = limit(a.min(b));
    let loose = limit(a.max(b));
    assert!(tight.is_finite() && loose.is_finite());
    assert_eq!(limit(0), best.0);
    match direction {
        Direction::LowerIsBetter => assert!(best.0 <= tight && tight <= loose),
        Direction::HigherIsBetter => assert!(best.0 >= tight && tight >= loose && loose >= 0.0),
    }
}

fn floor_saturates_at_zero() {
    let tolerance = Percent(kani::any());
    kani::assume(tolerance.0 >= 100);
    let best = Number(kani::any());
    kani::assume(best.0.is_finite() && best.0 >= 0.0);
    assert_eq!(
        perf::threshold(best, tolerance, Direction::HigherIsBetter).0,
        0.0
    );
}

#[kani::proof]
#[kani::unwind(12)]
fn judgement_only_rewrites_strict_improvements() {
    let old = record(sample());
    let direction = direction();
    let tolerance = Percent(u32::from(kani::any::<u8>()));
    let policy = ToleranceKey {
        tool: old.key.tool.clone(),
        measure: old.key.measure.clone(),
    };
    let measured = Measured {
        key: old.key.clone(),
        value: sample(),
        lower: Spread::Absent,
        upper: Spread::Absent,
    };
    let standing = perf::standing_of(&measured, old.best, tolerance, direction);
    let outcome = perf::judge(
        std::slice::from_ref(&measured),
        std::slice::from_ref(&old),
        std::slice::from_ref(&old.key.tool),
        &BTreeMap::from([(policy.clone(), tolerance)]),
        &BTreeMap::from([(policy, direction)]),
    );
    assert_eq!(perf::holding(&outcome) == Holding::Breaks, standing.is_gt());
    assert_eq!(outcome.held.0, u32::from(standing.is_eq()));
    let rewritten = perf::rewritten(&outcome);
    let better = match direction {
        Direction::LowerIsBetter => measured.value < old.best,
        Direction::HigherIsBetter => measured.value > old.best,
    };
    assert_eq!(standing.is_lt(), better);
    if better {
        assert_eq!(rewritten, [record(measured.value)]);
        let limit = |best| perf::threshold(best, tolerance, direction).0;
        match direction {
            Direction::LowerIsBetter => assert!(limit(rewritten[0].best) <= limit(old.best)),
            Direction::HigherIsBetter => assert!(limit(rewritten[0].best) >= limit(old.best)),
        }
    } else {
        assert!(rewritten.is_empty());
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn invalid_measurements_break_without_rewriting() {
    let old = record(sample());
    let direction = direction();
    let value = kani::any::<f64>();
    let low = if kani::any() {
        kani::any::<f64>()
    } else {
        value
    };
    let high = if kani::any() {
        kani::any::<f64>()
    } else {
        value
    };
    kani::assume(
        !low.is_finite()
            || !value.is_finite()
            || !high.is_finite()
            || low < 0.0
            || low > value
            || value > high,
    );
    let measured = Measured {
        key: old.key.clone(),
        value: Number(value),
        lower: Spread::Given(Number(low)),
        upper: Spread::Given(Number(high)),
    };
    let tolerance = Percent(kani::any());
    assert!(perf::standing_of(&measured, old.best, tolerance, direction).is_gt());
    let policy = ToleranceKey {
        tool: old.key.tool.clone(),
        measure: old.key.measure.clone(),
    };
    let outcome = perf::judge(
        &[measured],
        &[old],
        &[],
        &BTreeMap::from([(policy.clone(), tolerance)]),
        &BTreeMap::from([(policy, direction)]),
    );
    assert_eq!(perf::holding(&outcome), Holding::Breaks);
    assert_eq!(outcome.regressed.len(), 1);
    assert_eq!(outcome.held.0, 0);
    assert!(perf::rewritten(&outcome).is_empty());
}
