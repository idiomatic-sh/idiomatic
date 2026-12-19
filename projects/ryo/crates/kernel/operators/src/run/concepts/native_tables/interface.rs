//! Borrow one active worker and its file for a native read.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_rows::interface::NativeRowsServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select the materializer before opening native input.
pub trait NativeTablesServicePort {
    /// Recorder selected by the composition root.
    type Kit: Instruments;
    /// Lend the selected recorder for the lifetime of the operation.
    fn observer(&self) -> &Self::Kit;
    /// Each read borrows one selected worker and one set of file inputs.
    type Rows<'a, S, P, R>: NativeRowsServicePort<Table = S::Table>
        + From<(
            &'a Self,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a P,
            &'a mut R,
        )> + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// Keep a worker's observer and its selected table projections together across read loans.
#[derive(Clone)]
pub(in crate::run::concepts) struct NativeReadPolicy<I, T> {
    /// The observer chosen for this worker.
    pub(in crate::run::concepts) instruments: I,
    /// Table projection policy selected alongside the observer.
    pub(in crate::run::concepts) tables: T,
}
