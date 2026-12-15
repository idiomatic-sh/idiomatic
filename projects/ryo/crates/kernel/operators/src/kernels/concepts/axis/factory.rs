//! Open a hierarchy worker for the lifetime of the selected readers.
use super::service::AxisService;
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select the hierarchy implementation and recorder before opening a file.
pub fn new<I>(kit: I) -> impl AxisBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    AxisFactory { kit }
}

/// Caller-selected hierarchy traversals share one recorder.
#[derive(Clone)]
struct AxisFactory<I> {
    /// All hierarchy walks report to the recorder selected by this caller.
    kit: I,
}

impl<I: Instruments> AxisBindingServicePort for AxisFactory<I> {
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
        W: RowWriteServicePort,
    {
        AxisService::<I, S, P, W>::new(
            &self.kit,
            input,
            domain.into(),
            edges.into(),
            inputs,
            writer,
        )
    }
}
