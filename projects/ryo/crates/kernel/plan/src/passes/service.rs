//! Marking passes service over expanded steps: uses, semijoins, counts, axes, and pushdown.

use crate::expansion::types::Steps;
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::passes::concepts::axis_marks::service::{mark_axes, pushdown_axis_domains};
use crate::passes::concepts::expressions::types::MarkCount;
use crate::passes::concepts::select_marks::service::{
    flatten_unions, mark_counts, mark_pushdowns, mark_semijoins,
};
use crate::passes::interface::Passes;
use instrumentation::{Instruments, MeasurementCount};

/// Concrete [`Passes`] service running uses, semijoins, counts, and axes passes.
#[derive(Debug)]
pub struct PassesService<I> {
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<I> PassesService<I> {
    /// Construct the marking passes service with its measuring adapter.
    #[must_use = "Constructing PassesService has no effect unless handed to LowerService."]
    pub fn new(instruments: I) -> Self
    where
        I: Instruments,
    {
        Self { instruments }
    }
}

impl<I: Instruments> Passes for PassesService<I> {
    fn mark(&self, steps: &mut Steps) {
        let uses_start = self.instruments.enter(PlanPoint::PassUses.into());
        let _flattened = flatten_unions(steps);
        self.instruments.leave(uses_start, &[]);

        let semijoin_start = self.instruments.enter(PlanPoint::PassSemijoins.into());
        let semijoined = mark_semijoins(steps);
        self.instruments
            .leave(semijoin_start, &[mark_measurement(semijoined)]);

        let count_start = self.instruments.enter(PlanPoint::PassCounts.into());
        let counted = mark_counts(steps);
        self.instruments
            .leave(count_start, &[mark_measurement(counted)]);

        let axis_start = self.instruments.enter(PlanPoint::PassAxes.into());
        let marked_axes = MarkCount(
            pushdown_axis_domains(steps).0 + mark_axes(steps).0 + mark_pushdowns(steps).0,
        );
        self.instruments
            .leave(axis_start, &[mark_measurement(marked_axes)]);
    }
}

/// Convert a [`MarkCount`] into the `rows_out` measurement counter.
fn mark_measurement(count: MarkCount) -> MeasurementCount {
    MeasurementCount {
        name: PlanCount::RowsOut.into(),
        value: u64::try_from(count.0).unwrap_or(u64::MAX).into(),
    }
}
