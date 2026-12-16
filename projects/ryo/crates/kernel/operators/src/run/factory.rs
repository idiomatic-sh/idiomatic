//! Bind the worker to the caller's recursive driver, owned frame and recorder.
use super::interface::RunServicePort;
use super::service::RunService;
use crate::frame_owner::interface::FrameOwnerServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the producer policy and ready frame. The frame supplies the
/// composition root's observer for both publication and request measurements.
pub fn new<S, D>(
    driver: D,
    frame: impl FrameOwnerServicePort<Store = S>,
) -> impl RunServicePort<S, Prefix = D::Prefix>
where
    S: Tables,
    D: RunDriverServicePort<S>,
{
    let instruments = frame.operation_observer().clone();
    RunService::new(driver, frame, instruments)
}
