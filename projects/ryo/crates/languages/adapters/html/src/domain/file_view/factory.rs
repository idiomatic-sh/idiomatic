//! Construct the measured file view behind its contract.

use super::interface::FileViewServicePort;

/// Bind the worker's recorder and node codec once for every relation.
pub(crate) fn new<I>(
    instruments: I,
    cells: impl ryo_language::Cells + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<I> + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::FileViewService::new(instruments, cells)
}
