//! Construct the component behind its contract.

/// Bind the worker's collaborators once for all files.
pub(crate) fn new<I, V, D>(
    instruments: I,
    view: V,
    documents: D,
) -> impl super::interface::WalkedValuesServicePort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<I>,
    D: crate::domain::walked_documents::interface::WalkedDocumentsServicePort<I>,
{
    super::service::WalkedValuesService::new(instruments, view, documents)
}
