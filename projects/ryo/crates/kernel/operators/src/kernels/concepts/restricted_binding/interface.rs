//! Bind the worker's selected capabilities to one bounded probe.
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort;
use crate::kernels::concepts::restricted_worker::interface::RestrictedWorkerServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the selected recorder to a bounded probe for the duration of its worker loan.
pub trait RestrictedBindingServicePort: Clone + Send + Sync {
    /// Instrumentation supplied by the composition root.
    type Kit: Instruments;
    /// Recorder shared by each borrowed session.
    fn observer(&self) -> &Self::Kit;
    /// Open a bounded probe without choosing collaborators during the operation.
    type Session<'a, 'input, O, S>: RestrictedServicePort<S>
        + From<(
            &'a Self,
            &'a O,
            &'a mut FileBuffers<S>,
            &'a [S::Reader<'input>],
        )> + 'a
    where
        Self: 'a,
        'input: 'a,
        O: PairedBindingServicePort
            + OutputBindingServicePort
            + ObservationServicePort
            + RestrictedWorkerServicePort
            + 'a,
        S: Tables + 'input;
}
