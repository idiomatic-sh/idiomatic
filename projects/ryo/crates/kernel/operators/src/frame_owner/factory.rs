//! Bind caller-selected dependencies behind the component contract.
use super::interface::FrameOwnerServicePort;
use super::service::FrameOwnerService;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Open the standard frame on the calling worker with its selected store.
/// A caller cannot replace the frame beneath live tables, even before binding a driver.
///
/// ```compile_fail,E0277
/// use ryo_operators::{run::types::FileBuffers, frame_owner::factory};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn change<S: WorkerTablesServicePort>(store: S) {
///     let mut worker = factory::new(store, instrumentation::Off);
///     let _ = std::borrow::BorrowMut::<FileBuffers<S>>::borrow_mut(&mut worker);
/// }
/// ```
pub fn new<S>(store: S, instruments: impl Instruments) -> impl FrameOwnerServicePort<Store = S>
where
    S: WorkerTablesServicePort,
{
    FrameOwnerService::new(FileBuffers::from(store), instruments)
}
