//! Bind caller-selected dependencies behind the component contract.
use super::interface::FrameOwnerServicePort;
use super::service::FrameOwnerService;
use crate::write_policy::interface::WritePolicyServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Open the standard frame on the calling worker with its selected store.
/// A caller cannot replace the frame beneath live tables, even before binding a driver.
///
/// ```compile_fail,E0277
/// use ryo_operators::{run::types::FileBuffers, frame_owner::factory};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn change<S: WorkerTablesServicePort>(store: S) {
///     let mut worker = factory::new(store, instrumentation::Off, ryo_operators::write_policy::factory::new);
///     let _ = std::borrow::BorrowMut::<FileBuffers<S>>::borrow_mut(&mut worker);
/// }
/// ```
///
/// A worker can lend its frame only once at a time.
///
/// ```compile_fail,E0499
/// use ryo_operators::frame_owner::{factory, interface::FrameOwnerServicePort as _};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn overlap<S: WorkerTablesServicePort>(store: S) {
///     let mut owner = factory::new(store, instrumentation::Off, ryo_operators::write_policy::factory::new);
///     let first = owner.lend();
///     let second = owner.lend();
///     drop((first, second));
/// }
/// ```
///
/// Even an exclusive borrow of storage cannot replace the selected worker's policy.
///
/// ```compile_fail,E0277
/// use ryo_operators::{run::types::FileBuffers, frame_owner::factory};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn rewrap<S: WorkerTablesServicePort>(frame: &mut FileBuffers<S>) {
///     let _ = factory::new(frame, instrumentation::Off, ryo_operators::write_policy::factory::new);
/// }
/// ```
///
/// A raw buffer cannot stand in for the owner's exclusive loan.
///
/// ```compile_fail,E0277
/// use ryo_operators::{run::types::FileBuffers, frame_owner::types::FrameLoan};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn bypass<S: WorkerTablesServicePort>(frame: &mut FileBuffers<S>) {
///     let _: FrameLoan<&mut FileBuffers<S>> = frame.into();
/// }
/// ```
pub fn new<S, I, W>(
    store: S,
    instruments: I,
    select: impl FnOnce(I) -> W,
) -> impl FrameOwnerServicePort<Store = S, Kit = I>
where
    S: WorkerTablesServicePort,
    I: Instruments,
    W: WritePolicyServicePort<Kit = I>,
{
    FrameOwnerService::new(store, instruments, select)
}
