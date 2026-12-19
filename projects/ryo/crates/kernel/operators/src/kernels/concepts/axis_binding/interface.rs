//! Select a hierarchy traversal for a borrowed source and destination.
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::kernels::concepts::axis_plan::interface::AxisPlanServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select both the inputs to request and the traversal that will consume them.
pub trait AxisBindingServicePort {
    /// Recorder for this policy's traversals.
    type Kit: Instruments;
    /// Borrow the observer selected at construction.
    fn observer(&self) -> &Self::Kit;
    /// Resolve input demand before any destination is opened.
    type Plan<'a, S, P>: AxisPlanServicePort<S> + From<(&'a Self, &'a P)> + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a;
    /// Keep all tables bound through the complete walk.
    type Walk<'scan, 'src, 'extra, S, P, W>: AxisServicePort<'scan, Kit = Self::Kit>
        + From<(
            &'scan Self,
            &'scan S::Reader<'src>,
            AxisRows<&'scan S::Reader<'extra>>,
            AxisRows<S::Reader<'extra>>,
            &'scan P,
            &'scan mut W,
        )> + 'scan
    where
        Self: 'scan,
        'src: 'scan,
        'extra: 'scan,
        S: Tables + 'src + 'extra,
        P: PlanInputsServicePort<S> + 'scan,
        W: RowWriteServicePort + 'scan;
}
