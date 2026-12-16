//! Open read-only keyed probe decisions for a worker.
use super::interface::KeyedServicePort;
use super::service::KeyedService;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Probe the current frame without taking ownership of its inputs.
pub(crate) fn new<'work, I, S, B>(
    kit: &'work I,
    buffers: &'work FileBuffers<S>,
    partitions: &'work B,
) -> impl KeyedServicePort<S> + 'work
where
    I: Instruments,
    S: WorkerTablesServicePort,
    B: PartitionBindingServicePort,
{
    KeyedService::new(kit, buffers, B::Probe::from((partitions, buffers)))
}
