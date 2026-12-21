//! The `perf` service: what a run's measurements mean against the lock's perf records, with no IO and no ports.

use std::collections::{BTreeMap, BTreeSet};

use super::types::{
    Holding, Improvement, Measured, PerfOutcome, Regression, Spread, ToleranceKey, Unseeded,
};
use crate::domain::manifest::types::{Direction, Percent, Tool};
use crate::domain::operations::types::{Count, MeasureKey, Number, PerfKey, PerfRecord};
use crate::domain::violations::types::ToolId;

/// The failure threshold for `best` under `tolerance` and `direction`:
/// for [`Direction::LowerIsBetter`], the ceiling `best * (1 + tolerance / 100)`;
/// for [`Direction::HigherIsBetter`], the floor `max(0, best * (1 - tolerance / 100))`.
#[must_use]
pub fn threshold(best: Number, tolerance: Percent, direction: Direction) -> Number {
    let value = match direction {
        Direction::LowerIsBetter => {
            if tolerance.0 == 0_u32 {
                best.0
            } else {
                let scaled = (best.0 * (100.0_f64 + f64::from(tolerance.0))) / 100.0_f64;
                if scaled.is_finite() {
                    scaled
                } else {
                    best.0 * (1.0_f64 + f64::from(tolerance.0) / 100.0_f64)
                }
            }
        }
        Direction::HigherIsBetter => {
            if tolerance.0 >= 100_u32 {
                0.0_f64
            } else {
                let raw = if tolerance.0 == 0_u32 {
                    best.0
                } else {
                    let remaining = 100_u32 - tolerance.0;
                    let scaled = (best.0 * f64::from(remaining)) / 100.0_f64;
                    if scaled.is_finite() {
                        scaled
                    } else {
                        best.0 * (f64::from(remaining) / 100.0_f64)
                    }
                };
                if raw <= 0.0_f64 { 0.0_f64 } else { raw }
            }
        }
    };
    Number(value)
}

/// The measurement's range, provided every endpoint is usable and the range contains the median.
/// A port can supply typed values without going through the wire format's validation.
#[must_use]
pub fn checked_range(measurement: &Measured) -> Option<std::ops::RangeInclusive<Number>> {
    let bound = |spread: Spread| match spread {
        Spread::Given(number) => number,
        Spread::Absent => measurement.value,
    };
    let low = bound(measurement.lower);
    let high = bound(measurement.upper);
    (low.0 >= 0.0_f64
        && low.0 <= measurement.value.0
        && measurement.value.0 <= high.0
        && high.0.is_finite())
    .then_some(low..=high)
}

/// Returns `Greater` for an invalid sample or best, or a regression beyond `tolerance`. Returns `Less` when even the conservative
/// end of its spread improved past `best`, `Equal` otherwise; a bound the tool did not report is the median.
#[must_use]
pub fn standing_of(
    measurement: &Measured,
    best: Number,
    tolerance: Percent,
    direction: Direction,
) -> std::cmp::Ordering {
    let Some(range) = checked_range(measurement) else {
        return std::cmp::Ordering::Greater;
    };
    if !best.0.is_finite() || best.0 < 0.0_f64 {
        return std::cmp::Ordering::Greater;
    }
    let limit = threshold(best, tolerance, direction).0;
    let (low, high) = (range.start().0, range.end().0);
    match direction {
        Direction::LowerIsBetter => {
            if low > limit {
                std::cmp::Ordering::Greater
            } else if high < best.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }
        Direction::HigherIsBetter => {
            if high < limit {
                std::cmp::Ordering::Greater
            } else if low > best.0 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }
    }
}

/// The tolerance each tool's manifest states for each of its measures: what `check` judges by and `up` raises by.
#[must_use]
pub fn allowances(tools: &[Tool]) -> BTreeMap<ToleranceKey, Percent> {
    tools
        .iter()
        .flat_map(|tool| {
            tool.tolerance.iter().map(|(measure, percent)| {
                (
                    ToleranceKey {
                        tool: tool.id.clone(),
                        measure: measure.clone(),
                    },
                    *percent,
                )
            })
        })
        .collect()
}

/// The direction each tool's manifest states for each of its measures: unlisted measures default to
/// [`Direction::LowerIsBetter`].
#[must_use]
pub fn directions(tools: &[Tool]) -> BTreeMap<ToleranceKey, Direction> {
    tools
        .iter()
        .flat_map(|tool| {
            tool.direction.iter().map(|(measure, direction)| {
                (
                    ToleranceKey {
                        tool: tool.id.clone(),
                        measure: measure.clone(),
                    },
                    *direction,
                )
            })
        })
        .collect()
}

/// The measures whose higher values are better: what the lock fold keeps the highest `best` for on
/// concurrent settings so uncertainty fails closed.
#[must_use]
pub fn higher_is_better(tools: &[Tool]) -> BTreeSet<MeasureKey> {
    tools
        .iter()
        .flat_map(|tool| {
            tool.direction
                .iter()
                .filter(|&(_, dir)| *dir == Direction::HigherIsBetter)
                .map(|(measure, _)| MeasureKey {
                    tool: tool.id.clone(),
                    measure: measure.clone(),
                })
        })
        .collect()
}

/// The records whose tool completed (`ran`) and no longer reports them.
#[must_use]
pub fn resolved(measured: &[Measured], records: &[PerfRecord], ran: &[ToolId]) -> Vec<PerfRecord> {
    let seen: BTreeSet<&PerfKey> = measured.iter().map(|each| &each.key).collect();
    records
        .iter()
        .filter(|record| ran.contains(&record.key.tool) && !seen.contains(&record.key))
        .cloned()
        .collect()
}

/// Judges `measured` against `records`, applying per-measure tolerances in `allowed` and directions in `oriented`
/// (defaulting to 0% tolerance and [`Direction::LowerIsBetter`]); a record of a tool in `ran` that reports it no longer
/// is resolved.
#[must_use]
pub fn judge(
    measured: &[Measured],
    records: &[PerfRecord],
    ran: &[ToolId],
    allowed: &BTreeMap<ToleranceKey, Percent>,
    oriented: &BTreeMap<ToleranceKey, Direction>,
) -> PerfOutcome {
    let recorded: BTreeMap<&PerfKey, &PerfRecord> =
        records.iter().map(|record| (&record.key, record)).collect();
    let mut outcome = PerfOutcome::default();
    for each in measured {
        let value = each.value;
        let Some(record) = recorded.get(&each.key).copied() else {
            outcome.unseeded.push(Unseeded {
                key: each.key.clone(),
                value,
            });
            continue;
        };
        let policy_key = ToleranceKey {
            tool: each.key.tool.clone(),
            measure: each.key.measure.clone(),
        };
        let tolerance = allowed.get(&policy_key).copied().unwrap_or_default();
        let direction = oriented.get(&policy_key).copied().unwrap_or_default();
        match standing_of(each, record.best, tolerance, direction) {
            std::cmp::Ordering::Greater => outcome.regressed.push(Regression {
                record: record.clone(),
                value,
                tolerance,
                direction,
            }),
            std::cmp::Ordering::Less => outcome.improved.push(Improvement {
                record: record.clone(),
                value,
                direction,
            }),
            std::cmp::Ordering::Equal => outcome.held = Count(outcome.held.0.saturating_add(1)),
        }
    }
    outcome.resolved = resolved(measured, records, ran);
    outcome
}

/// What the outcome means for the run: it breaks it on a regression, a median nothing seeds, or a record to drop.
#[must_use]
pub fn holding(outcome: &PerfOutcome) -> Holding {
    if outcome.regressed.is_empty() && outcome.unseeded.is_empty() && outcome.resolved.is_empty() {
        Holding::Holds
    } else {
        Holding::Breaks
    }
}

/// The records an improvement rewrites: each at its new best, keeping its reasons.
#[must_use]
pub fn rewritten(outcome: &PerfOutcome) -> Vec<PerfRecord> {
    outcome
        .improved
        .iter()
        .map(|improved| PerfRecord {
            best: improved.value,
            ..improved.record.clone()
        })
        .collect()
}
