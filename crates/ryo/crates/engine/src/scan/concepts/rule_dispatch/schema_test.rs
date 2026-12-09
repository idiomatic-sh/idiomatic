//! Unit tests for `rule_dispatch::schema` (`inc_rule` and `flush_buffer_counts`).

use super::schema::{flush_buffer_counts, inc_rule};
use crate::scan::concepts::outcomes::types::{RuleCount, ScanCounters};
use instrumentation::Off;
use ryo_operators::StepCount;
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{Count, WorkerShare};

#[test]
fn inc_rule_increments_monotonically() {
    let mut count = RuleCount::from(0_u64);
    inc_rule(&mut count);
    inc_rule(&mut count);
    assert_eq!(count, RuleCount::from(2_u64));
}

#[test]
fn flush_buffer_counts_accumulates_without_overwriting_prior_totals() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let buffers = ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let mut counters = ScanCounters {
        step_runs: StepCount::from(5_u64),
        nodes_made: StepCount::from(3_u64),
        ..ScanCounters::default()
    };
    flush_buffer_counts(&buffers, &mut counters);
    assert_eq!(counters.step_runs, StepCount::from(5_u64));
    assert_eq!(counters.nodes_made, StepCount::from(3_u64));
}
