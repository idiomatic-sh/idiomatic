//! Install the worker's symbol service and recorder before any file is opened.
use super::interface::UnaryBindingServicePort;
use super::service::UnaryBindingService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Configure single-source operations for the worker.
pub fn new(
    kit: impl Instruments,
    words: impl InternServicePort,
) -> impl UnaryBindingServicePort + Clone + Send + Sync {
    UnaryBindingService::new(kit, words)
}
