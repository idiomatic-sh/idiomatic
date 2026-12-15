//! Register the operator allocations suite.
#[path = "active_kernel/allocations_suite.rs"]
mod active_kernel;
#[path = "compare/allocations_suite.rs"]
mod compare;
#[path = "kernel_prepare/allocations_suite.rs"]
mod kernel_prepare;
#[path = "kernels/allocations_suite.rs"]
mod kernels;
#[path = "operator_catalog/allocations_suite.rs"]
mod operator_catalog;
#[path = "prefix/allocations_suite.rs"]
mod prefix;
#[path = "prepare/allocations_suite.rs"]
mod prepare;
#[path = "producer.rs"]
mod producer;
#[path = "run/allocations_suite.rs"]
mod run;
#[path = "run_driver/allocations_suite.rs"]
mod run_driver;
#[path = "snapshot/allocations_suite.rs"]
mod snapshot;
#[path = "stops/allocations_suite.rs"]
mod stops;
#[path = "worker/allocations_suite.rs"]
mod worker;

use dhat::HeapStats;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName, PullPoint};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Measure just the selected production span within a public worker request.
#[derive(Clone)]
struct SpanBudget {
    /// Production point under test.
    point: &'static str,
    /// Completed calls, including the warmup.
    calls: Arc<AtomicU64>,
    /// Blocks allocated by the last completed call.
    blocks: Arc<AtomicU64>,
}

impl SpanBudget {
    fn new(point: &'static str) -> Self {
        Self {
            point,
            calls: Arc::default(),
            blocks: Arc::default(),
        }
    }

    fn last(&self, calls: u64) -> u64 {
        assert_eq!(self.calls.load(Ordering::Relaxed), calls);
        self.blocks.load(Ordering::Relaxed)
    }
}

impl Instruments for SpanBudget {
    type Start = Option<u64>;
    fn enter(&self, point: PointName) -> Self::Start {
        (<&str>::from(point) == self.point).then(|| HeapStats::get().total_blocks)
    }
    fn enter_pull(&self, _: PullPoint) -> Self::Start {
        None
    }
    fn leave(&self, start: Self::Start, _: &[MeasurementCount]) {
        if let Some(before) = start {
            self.blocks
                .store(HeapStats::get().total_blocks - before, Ordering::Relaxed);
            let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}
