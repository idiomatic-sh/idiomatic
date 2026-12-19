//! Select the partition policy independently of the current file.
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::partition_filter::interface::PartitionFilterServicePort;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The same worker supplies both eligibility checks and ordered filtering.
pub trait PartitionBindingServicePort {
    /// Recorder shared by both stages.
    type Kit: Instruments;
    /// Borrow the selected observer.
    fn observer(&self) -> &Self::Kit;
    /// An eligibility check can coexist with other readers of this frame.
    type Probe<'a, S>: PartitionProbeServicePort + From<(&'a Self, &'a FileBuffers<S>)> + 'a
    where
        Self: 'a,
        S: Tables + 'a;
    /// Filtering borrows the writer, scratch and source reader exclusively for this invocation.
    type Filter<'a, 'r, S>: PartitionFilterServicePort<S>
        + From<(
            &'a Self,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a S::Reader<'r>,
        )> + 'a
    where
        Self: 'a,
        S: Tables + 'a + 'r,
        'r: 'a;
}
