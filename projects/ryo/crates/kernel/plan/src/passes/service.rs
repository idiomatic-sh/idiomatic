//! Marking passes service over expanded steps: uses, semijoins, counts, axes, and pushdown.
use crate::expansion::types::Steps;
use crate::lower::constants::PlanPoint;
use crate::passes::concepts::axis_marks::service as axis_marks;
use crate::passes::concepts::axis_marks::service::AxisMarks;
use crate::passes::concepts::expressions::service::FilterExpressions;
use crate::passes::concepts::expressions::types::MarkCount;
use crate::passes::concepts::select_marks::service as select_marks;
use crate::passes::concepts::select_marks::service::SelectMarks;
use crate::passes::interface::Passes;
use instrumentation::Instruments;

/// Concrete [`Passes`] service running uses, semijoins, counts, and axes passes.
#[derive(Debug)]
pub struct PassesService<I> {
    /// Measuring adapter injected at construction.
    instruments: I,
    /// Reduce traversals whose related column is unused.
    axes: AxisMarks<I>,
    /// Translate and push total consumer restrictions into joins.
    filters: FilterExpressions<I>,
    /// Owns the analysis and replacement of semijoin candidates.
    selects: SelectMarks<I>,
}

impl<I> PassesService<I> {
    /// Construct the marking passes service with its measuring adapter.
    #[must_use = "Constructing PassesService has no effect unless handed to LowerService."]
    pub fn new(instruments: I) -> Self
    where
        I: Instruments,
    {
        Self {
            filters: FilterExpressions::new(instruments.clone()),
            axes: AxisMarks::new(instruments.clone()),
            selects: SelectMarks::new(instruments.clone()),
            instruments,
        }
    }
}

impl<I: Instruments> Passes for PassesService<I> {
    fn mark(&self, steps: &mut Steps) {
        let uses_start = self.instruments.enter(PlanPoint::PassUses.into());
        let _flattened = select_marks::flatten_unions(steps);
        self.instruments.leave(uses_start, &[]);

        self.selects.mark_semijoins(steps);

        let count_start = self.instruments.enter(PlanPoint::PassCounts.into());
        let counted = select_marks::mark_counts(steps);
        self.instruments.leave(count_start, &[counted.into()]);

        let axis_start = self.instruments.enter(PlanPoint::PassAxes.into());
        let marked_axes = MarkCount(
            axis_marks::pushdown_axis_domains(steps).0
                + self.axes.mark_axes(steps).0
                + self.filters.mark_pushdowns(steps).0,
        );
        self.instruments.leave(axis_start, &[marked_axes.into()]);
    }
}
