//! Bind paired operator ordering to the current worker recorder.
use super::interface::SelectOrderServicePort;
use super::service::SelectOrderService;
use instrumentation::Instruments;

/// Use the same ordering policy throughout one kernel execution.
pub fn new(kit: impl Instruments) -> impl SelectOrderServicePort + Clone + Send + Sync {
    SelectOrderService::new(kit)
}
