//! Construct the component behind its contract.

/// Bind the worker's inputs for all files.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    cells: C,
) -> impl super::interface::FileViewServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
    C: ryo_language::Cells + Clone + Send + Sync + 'static,
{
    super::service::FileViewService::new(instruments, dictionaries, cells)
}
