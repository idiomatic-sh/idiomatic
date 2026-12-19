//! Construct the component behind its contract.
use super::interface::DocumentsServicePort;
use super::service::DocumentsService;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Instruments;

/// Bind the worker's collaborators once for all files.
pub(crate) fn new<I, V>(instruments: I, view: V) -> impl DocumentsServicePort<I>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    DocumentsService::new(instruments, view)
}
