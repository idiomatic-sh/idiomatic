//! Assemble the Go module line reader.
use super::interface::ModuleLinesServicePort;
use crate::domain::literals::interface::LiteralTextServicePort;
/// Bind literal decoding and timing to the file worker.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    literals: impl LiteralTextServicePort + Clone + Send + Sync + 'static,
) -> impl ModuleLinesServicePort + Clone + Send + Sync + 'static {
    super::service::ModuleLinesService::new(instruments, literals)
}
