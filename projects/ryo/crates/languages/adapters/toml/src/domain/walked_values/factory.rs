//! Construct the component behind its contract.

/// Bind the worker's collaborators once for all files.
pub(crate) fn new<I, V>(
    instruments: I,
    view: V,
) -> impl super::interface::WalkedValuesServicePort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
{
    super::service::WalkedValuesService::new(instruments, view)
}
