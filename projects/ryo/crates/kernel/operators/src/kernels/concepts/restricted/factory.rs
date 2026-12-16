//! Bind keyed probes to a worker's table storage.
use super::interface::RestrictedServicePort;
use super::service::RestrictedService;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Construct a scoped keyed worker using the selected pair implementation.
pub(crate) fn new<'work, 'input, I, O, S>(
    kit: &'work I,
    owner: &'work O,
    buffers: &'work mut FileBuffers<S>,
    inputs: &'work [S::Reader<'input>],
) -> impl RestrictedServicePort<S> + 'work
where
    I: Instruments,
    O: PairedBindingServicePort + ObservationServicePort + OutputBindingServicePort,
    S: WorkerTablesServicePort + 'input,
    'input: 'work,
{
    RestrictedService::new(kit, owner, buffers, inputs)
}
