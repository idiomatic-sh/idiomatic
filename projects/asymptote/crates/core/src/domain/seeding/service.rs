//! The `seeding` service: the perf records `up` writes, with no IO and no ports.

use std::collections::BTreeMap;

use asymptote_values::domain::manifest::types::{Direction, Percent};
use asymptote_values::domain::operations::types::Reason;
use asymptote_values::domain::operations::types::{PerfKey, PerfRecord};
use asymptote_values::domain::perf::service::{checked_range, standing_of};
use asymptote_values::domain::perf::types::{Measured, ToleranceKey};
use asymptote_values::domain::violations::types::ToolId;

/// The records `up` writes for a run of `measured`: a median with no record seeds one, and a run that regressed beyond
/// its record's tolerance in `allowed` under its direction in `oriented` (the same rule `check` judges by) accepts the
/// new median and appends the reason, each of a tool in `tools` (any, when none is named): a run `check` holds is never
/// rewritten.
#[must_use]
pub fn seeding(
    measured: &[Measured],
    records: &[PerfRecord],
    tools: &[ToolId],
    allowed: &BTreeMap<ToleranceKey, Percent>,
    oriented: &BTreeMap<ToleranceKey, Direction>,
    reason: &Reason,
) -> Vec<PerfRecord> {
    let recorded: BTreeMap<&PerfKey, &PerfRecord> =
        records.iter().map(|record| (&record.key, record)).collect();
    let mut written = Vec::new();
    for each in measured
        .iter()
        .filter(|each| tools.is_empty() || tools.contains(&each.key.tool))
    {
        // Invalid input breaks check, but can never be accepted as a baseline.
        if checked_range(each).is_none() {
            continue;
        }
        let key = each.key.clone();
        let policy_key = ToleranceKey {
            tool: each.key.tool.clone(),
            measure: each.key.measure.clone(),
        };
        let tolerance = allowed.get(&policy_key).copied().unwrap_or_default();
        let direction = oriented.get(&policy_key).copied().unwrap_or_default();
        let mut reasons = match recorded.get(&key).copied() {
            None => Vec::new(),
            Some(record) if standing_of(each, record.best, tolerance, direction).is_gt() => {
                record.reasons.clone()
            }
            Some(_) => continue,
        };
        reasons.push(reason.clone());
        written.push(PerfRecord {
            key,
            best: each.value,
            reasons,
        });
    }
    written
}
