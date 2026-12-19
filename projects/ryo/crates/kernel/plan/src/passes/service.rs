//! Marking passes over expanded steps.
use super::interface::PassesServicePort;
use crate::expansion::types::Steps;
use crate::lower::constants::PlanPoint;
use crate::passes::concepts::axis_marks::interface::AxisMarksServicePort;
use crate::passes::concepts::plan_expressions::interface::PlanExpressionsServicePort;
use crate::passes::concepts::plan_expressions::types::MarkCount;
use crate::passes::concepts::select_marks::interface::SelectMarksServicePort;
use instrumentation::Instruments;
/// Mark one expanded pack for execution.
#[derive(Clone, Debug)]
pub(super) struct PassesService<I, E, A, S> {
    /// The selected recorder.
    instruments: I,
    /// Inspect expression reads and input ordinals.
    expressions: E,
    /// Reduce axes whose related column is unused.
    axes: A,
    /// Mark semijoins and counts and flatten unions.
    selects: S,
}

impl<
    I: Instruments,
    E: PlanExpressionsServicePort,
    A: AxisMarksServicePort,
    S: SelectMarksServicePort,
> PassesService<I, E, A, S>
{
    /// Bind the selected instruments and collaborators once for all packs.
    pub(super) fn new(instruments: I, expressions: E, axes: A, selects: S) -> Self {
        Self {
            instruments,
            expressions,
            axes,
            selects,
        }
    }
}

impl<
    I: Instruments,
    E: PlanExpressionsServicePort,
    A: AxisMarksServicePort,
    S: SelectMarksServicePort,
> PassesServicePort for PassesService<I, E, A, S>
{
    /// Apply the ordered passes to one pack of expanded steps.
    fn mark(&self, steps: &mut Steps) {
        let uses_start = self.instruments.enter(PlanPoint::PassUses.into());
        let _flattened = self.selects.flatten_unions(steps);
        self.instruments.leave(uses_start, &[]);

        self.selects.mark_semijoins(steps);

        let count_start = self.instruments.enter(PlanPoint::PassCounts.into());
        let counted = self.selects.mark_counts(steps);
        self.instruments.leave(count_start, &[counted.into()]);

        let axis_start = self.instruments.enter(PlanPoint::PassAxes.into());
        let marked_axes = MarkCount(
            self.axes.pushdown_axis_domains(steps).0
                + self.axes.mark_axes(steps).0
                + self.expressions.mark_pushdowns(steps).0,
        );
        self.instruments.leave(axis_start, &[marked_axes.into()]);
    }
}
