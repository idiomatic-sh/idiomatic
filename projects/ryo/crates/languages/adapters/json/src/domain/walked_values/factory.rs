//! Construct the component behind its contract.

/// Bind the worker's inputs for all files.
pub(crate) fn new<I, V, D>(
    instruments: I,
    view: V,
    decoded: D,
) -> impl super::interface::WalkedValuesServicePort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    D: ryo_language::Decoded + Clone + Send + Sync + 'static,
{
    super::service::WalkedValuesService::new(instruments, view, decoded)
}
