//! Bind the worker to the caller's recursive driver, owned frame and recorder.
use super::interface::RunServicePort;
use super::service::RunService;
use crate::file_run::interface::FileRunServicePort;
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the producer policy and pass the frame observer to the selected session factory.
/// Pass `file_run::factory::new` to keep publication and request events on that observer.
pub fn new<S, D, F, Files>(
    driver: D,
    frame: F,
    sessions: impl FnOnce(F::Kit) -> Files,
) -> impl RunServicePort<S, Prefix = D::Prefix>
where
    S: Tables,
    F: FrameOwnerServicePort<Store = S>,
    Files: FileRunServicePort<Kit = F::Kit>,
    D: RunDriverServicePort<S>,
{
    let instruments = frame.operation_observer().clone();
    RunService::new(driver, frame, sessions, instruments)
}
