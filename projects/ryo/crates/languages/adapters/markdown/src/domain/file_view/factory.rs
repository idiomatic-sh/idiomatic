//! Construct the component behind its contract.

use super::interface::FileViewServicePort;

/// Bind the worker's recorder and selected dependencies.
pub(crate) fn new<I>(
    instruments: I,
    cells: impl ryo_language::Cells + Clone + Send + Sync + 'static,
    targets: impl ryo_language::Targets + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<I>
where
    I: ryo_language::Instruments,
{
    super::service::FileViewService::new(instruments, cells, targets)
}
