//! Construct the component behind its contract.

/// Bind the worker's inputs for all files.
pub(crate) fn new<I, C>(instruments: I, cells: C) -> impl super::interface::FileViewServicePort<I>
where
    I: ryo_language::Instruments,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
{
    super::service::FileViewService::new(instruments, cells)
}
