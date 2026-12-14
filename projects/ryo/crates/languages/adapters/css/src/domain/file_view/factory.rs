//! Construct the file reader behind its contract.

/// Bind the worker's measuring kit and node identifier codec.
pub(crate) fn new<I, C>(
    instruments: I,
    cells: C,
) -> impl super::interface::FileViewServicePort<I> + Clone
where
    I: ryo_language::Instruments,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
{
    super::service::FileViewService::new(instruments, cells)
}
