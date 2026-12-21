//! Bounded proofs for one diagnostic key and one performance measure.
#![cfg(kani)]

use std::collections::BTreeMap;

use asymptote_core::domain::{ratchet::service as ratchet, seeding::service as seeding};
use asymptote_values::domain::judgement::types::{Judgement, Relocated, Resolution, Resolved};
use asymptote_values::domain::manifest::types::{Direction, Percent};
use asymptote_values::domain::operations::types::{
    Count, Day, Number, PerfKey, PerfRecord, Provenance, Reason, Record,
};
use asymptote_values::domain::perf::types::{Measured, Spread, ToleranceKey};
use asymptote_values::domain::renames::types::Carried;
use asymptote_values::domain::violations::types::{
    Fingerprint, Fingerprinted, Id, Key, Level, Place, Standing, Suppression, Violation,
};

fn record(count: u32) -> Record {
    Record {
        id: Id::default(),
        key: Key {
            tool: Default::default(),
            rule: Default::default(),
            path: Default::default(),
            level: Level::Error,
            standing: Standing::Reported,
            fingerprint: Fingerprint(1),
        },
        count: Count(count),
        message: Default::default(),
        since_rev: Provenance::Unknown,
        since: Day::default(),
        reasons: Vec::new(),
    }
}

// Use a wider oracle so even two full-width counts fit before clamping.
fn capped(sum: u64) -> u64 {
    sum.min(u64::from(u32::MAX))
}

#[kani::proof]
#[kani::unwind(12)]
fn accepting_saturates_on_insertion_and_increment() {
    let before = kani::any::<u32>();
    let old = record(before);
    let known = Violation {
        tool: old.key.tool.clone(),
        rule: old.key.rule.clone(),
        path: old.key.path.clone(),
        level: old.key.level,
        fingerprint: Fingerprinted::Known(old.key.fingerprint),
        suppression: Suppression::Unsuppressed,
        place: Place::File,
        message: old.message.clone(),
    };
    let mut second = known.clone();
    let keyed = kani::any::<bool>();
    if !keyed {
        second.fingerprint = Fingerprinted::Unknown;
    }
    let accepted = ratchet::accepting(
        &[old],
        &[known, second],
        &Provenance::Unknown,
        &Day::default(),
        Some(&Reason("r".into())),
        &|_| Id::default(),
    );
    assert_eq!(accepted.unkeyed.0, u32::from(!keyed));
    assert_eq!(accepted.records.len(), 1);
    let count = accepted.records[0].count.0;
    assert_eq!(
        u64::from(count),
        capped(u64::from(before) + 1 + u64::from(keyed))
    );
    assert!(count > 0);
}

#[kani::proof]
#[kani::unwind(12)]
fn lowering_never_keeps_zero_or_wraps() {
    let remaining = kani::any::<u32>();
    let resolved = kani::any::<u32>();
    let first = kani::any::<u32>();
    let second = kani::any::<u32>();
    let old = record(remaining.saturating_add(resolved));
    let moved = |count| Relocated {
        record: old.clone(),
        to: old.key.clone(),
        count: Count(count),
    };
    let outcome = Judgement {
        relocated: vec![moved(first), moved(second)],
        resolved: vec![Resolved {
            record: old,
            count: Count(resolved),
            remaining: Count(remaining),
            resolution: Resolution::NotReported,
        }],
        ..Judgement::default()
    };
    let result = ratchet::lowering(&outcome, &Carried::default());
    let away = u64::from(first) + u64::from(second);
    if away >= u64::from(remaining) {
        assert!(result.lowered.is_empty());
        assert!(result.changes.added.is_empty());
        assert_eq!(result.dropped.len(), 1);
    } else {
        assert_eq!(result.lowered.len(), 1);
        let lowered = &result.lowered[0];
        assert!(lowered.record.count.0 > 0);
        assert_eq!(
            u64::from(lowered.record.count.0) + away,
            u64::from(remaining)
        );
        assert_eq!(
            u64::from(lowered.from.0),
            capped(u64::from(remaining) + u64::from(resolved))
        );
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn seeding_preserves_every_holding_record() {
    let sample = || u32::from(kani::any::<u8>());
    let best = sample();
    let median = sample();
    let tolerance = sample();
    let key = PerfKey {
        tool: Default::default(),
        benchmark: Default::default(),
        measure: Default::default(),
    };
    let policy = ToleranceKey {
        tool: key.tool.clone(),
        measure: key.measure.clone(),
    };
    let direction = if kani::any() {
        Direction::HigherIsBetter
    } else {
        Direction::LowerIsBetter
    };
    let allowed = BTreeMap::from([(policy.clone(), Percent(tolerance))]);
    let oriented = BTreeMap::from([(policy, direction)]);
    let old = [PerfRecord {
        key: key.clone(),
        best: Number(f64::from(best)),
        reasons: Vec::new(),
    }];
    let value = Number(f64::from(median));
    let low = if kani::any() { 0 } else { median };
    let high = if kani::any() { 255 } else { median };
    let measured = [Measured {
        key,
        value,
        lower: Spread::Given(Number(f64::from(low))),
        upper: Spread::Given(Number(f64::from(high))),
    }];
    // Compare in hundredths with exact integer arithmetic, independent of the floating-point implementation.
    let holds = match direction {
        Direction::LowerIsBetter => low * 100 <= best * (100 + tolerance),
        Direction::HigherIsBetter => high * 100 >= best * 100_u32.saturating_sub(tolerance),
    };
    let written = seeding::seeding(
        &measured,
        &old,
        &[],
        &allowed,
        &oriented,
        &Reason("r".into()),
    );
    if holds {
        assert!(written.is_empty());
    } else {
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].best, value);
    }
}
