//! Open a hierarchy worker for the lifetime of the selected readers.
use super::service::AxisService;
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Use the instrumentation selected by the parent kernel.
pub(crate) fn new<'scan, 'src, 'extra, I, S, P, W>(
    kit: &'scan I,
    input: &'scan S::Reader<'src>,
    domain: Option<&'scan S::Reader<'extra>>,
    edges: Option<S::Reader<'extra>>,
    inputs: &'scan P,
    writer: &'scan mut W,
) -> impl AxisServicePort<'scan> + 'scan
where
    I: Instruments,
    'src: 'scan,
    'extra: 'scan,
    S: Tables + 'src + 'extra,
    P: PlanInputsServicePort<S>,
    W: RowWriteServicePort,
{
    AxisService::<I, S, P, W>::new(kit, input, domain, edges, inputs, writer)
}
