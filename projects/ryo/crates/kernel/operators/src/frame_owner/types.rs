//! A frame implementation can lend its buffers to the kernel without exposing them to clients.

/// A shared or exclusive borrow supplied by the frame owner.
/// Only an existing exclusive loan can yield another, shorter exclusive loan.
///
/// ```compile_fail,E0423
/// use ryo_operators::frame_owner::types::FrameLoan;
/// fn inject<T>(dependency: &mut T) {
///     let _ = FrameLoan(dependency);
/// }
/// ```
///
/// ```compile_fail,E0277
/// use ryo_operators::{frame_owner::types::FrameLoan, run::types::FileBuffers};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn borrow_store<S: WorkerTablesServicePort>(loan: &FrameLoan<&FileBuffers<S>>) {
///     let _ = AsRef::<S>::as_ref(loan);
/// }
/// ```
///
/// A session can reborrow a loan without exchanging storage between workers.
///
/// ```
/// use ryo_operators::{frame_owner::types::FrameLoan, run::types::FileBuffers};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn reborrow<'a, S: WorkerTablesServicePort>(loan: &'a mut FrameLoan<&mut FileBuffers<S>>) -> FrameLoan<&'a mut FileBuffers<S>> {
///     FrameLoan::from(loan)
/// }
/// ```
///
/// ```compile_fail,E0616
/// use ryo_operators::{frame_owner::types::FrameLoan, run::types::FileBuffers};
/// use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// fn swap_storage<S: WorkerTablesServicePort>(left: FrameLoan<&mut FileBuffers<S>>, right: FrameLoan<&mut FileBuffers<S>>) {
///     std::mem::swap(left.0, right.0);
/// }
/// ```
#[derive(Debug)]
pub struct FrameLoan<B>(pub(crate) B);

impl<'a, T> From<&'a mut FrameLoan<&mut T>> for FrameLoan<&'a mut T> {
    fn from(loan: &'a mut FrameLoan<&mut T>) -> Self {
        Self(loan.0)
    }
}
