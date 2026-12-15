//! Bind paired operator ordering to the current worker recorder.
use super::interface::SelectOrderServicePort;
use super::service::SelectOrderService;
use instrumentation::Instruments;

/// Use the same ordering policy throughout one kernel execution.
pub(crate) fn new(kit: &impl Instruments) -> impl SelectOrderServicePort {
    SelectOrderService::new(kit)
}
