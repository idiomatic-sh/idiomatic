//! Construct the component behind its contract.
use super::interface::WalkedDocumentsServicePort;
use super::service::WalkedDocumentsService;
use crate::domain::documents::interface::DocumentsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::key_slots::interface::KeySlotsServicePort;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::Instruments;

/// Bind the worker's collaborators once for all files.
pub(crate) fn new<I, V, D, K, M>(
    instruments: I,
    view: V,
    documents: D,
    slots: K,
    model: M,
) -> impl WalkedDocumentsServicePort<I>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    D: DocumentsServicePort<I>,
    K: KeySlotsServicePort + Clone + Send + Sync + 'static,
    M: ModelServicePort + Clone + Send + Sync + 'static,
{
    WalkedDocumentsService::new(instruments, view, documents, slots, model)
}
