//! Construct the measured file view behind its contract.

use super::interface::FileViewServicePort;

/// Bind the worker's recorder and node codec once for every relation.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    cells: impl ryo_language::Cells + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort + Clone + Send + Sync + 'static {
    super::service::FileViewService::new(instruments, cells)
}
