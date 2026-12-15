//! Select a hierarchy traversal for a borrowed source and destination.
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the plan inputs, including the optional materialized domain and hierarchy.
pub trait AxisBindingServicePort {
    /// Keep all tables bound through the complete walk.
    fn axis<'scan, 'src, 'extra, S, P, W>(
        &'scan self,
        input: &'scan S::Reader<'src>,
        domain: AxisRows<&'scan S::Reader<'extra>>,
        edges: AxisRows<S::Reader<'extra>>,
        inputs: &'scan P,
        writer: &'scan mut W,
    ) -> impl AxisServicePort<'scan> + 'scan
    where
        'src: 'scan,
        'extra: 'scan,
        S: Tables + 'src + 'extra,
        P: PlanInputsServicePort<S>,
        W: RowWriteServicePort;
}
