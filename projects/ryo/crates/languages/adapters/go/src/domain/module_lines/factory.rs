//! Assemble the Go module line reader.
use super::interface::ModuleLinesServicePort;
use super::service::ModuleLinesService;
use crate::domain::literals::interface::LiteralTextServicePort;
use ryo_language::Instruments;

/// Bind literal decoding and timing to the file worker.
pub(crate) fn new(
    instruments: impl Instruments,
    literals: impl LiteralTextServicePort + Clone + Send + Sync + 'static,
) -> impl ModuleLinesServicePort + Clone + Send + Sync + 'static {
    ModuleLinesService::new(instruments, literals)
}
