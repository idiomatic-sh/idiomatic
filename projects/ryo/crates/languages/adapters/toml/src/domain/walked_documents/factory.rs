//! Construct the component behind its contract.

/// Bind the worker's collaborators once for all files.
pub(crate) fn new<I, V, D, K, M>(
    instruments: I,
    view: V,
    documents: D,
    slots: K,
    model: M,
) -> impl super::interface::WalkedDocumentsServicePort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    D: crate::domain::documents::interface::DocumentsServicePort<I>,
    K: crate::domain::key_slots::interface::KeySlotsServicePort + Clone + Send + Sync + 'static,
    M: crate::domain::model::interface::ModelServicePort + Clone + Send + Sync + 'static,
{
    super::service::WalkedDocumentsService::new(instruments, view, documents, slots, model)
}
