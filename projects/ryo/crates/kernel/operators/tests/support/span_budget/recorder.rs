//! Observe allocation counts at one production boundary.
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName, PullPoint};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Measure just the selected production span within a public worker request.
#[derive(Clone)]
pub(crate) struct SpanBudget {
    /// Production point under test.
    point: &'static str,
    /// Counter selected by the allocation test.
    sample: fn() -> u64,
    /// Completed calls, including the warmup.
    calls: Arc<AtomicU64>,
    /// Blocks allocated by the last completed call.
    blocks: Arc<AtomicU64>,
}

impl SpanBudget {
    /// Watch the specified point across warmup and measured requests.
    pub(crate) fn new(point: &'static str, sample: fn() -> u64) -> Self {
        Self {
            point,
            sample,
            calls: Arc::default(),
            blocks: Arc::default(),
        }
    }

    /// Check the call count and return the last completed outer span.
    pub(crate) fn last(&self, calls: u64) -> u64 {
        assert_eq!(self.calls.load(Ordering::Relaxed), calls);
        self.blocks.load(Ordering::Relaxed)
    }
}

impl Instruments for SpanBudget {
    type Start = Option<u64>;
    fn enter(&self, point: PointName) -> Self::Start {
        (<&str>::from(point) == self.point).then(self.sample)
    }
    fn enter_pull(&self, _: PullPoint) -> Self::Start {
        None
    }
    fn leave(&self, start: Self::Start, _: &[MeasurementCount]) {
        if let Some(before) = start {
            self.blocks
                .store((self.sample)() - before, Ordering::Relaxed);
            let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}
