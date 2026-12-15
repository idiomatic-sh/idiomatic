//! Bind a walked file's traversal and recorder.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::{Dictionaries, ElementReads, Instruments, SymbolTable};

/// Build the shared file view for this Rust worker.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    elements: impl ElementReads + Clone + Send + Sync,
    symbols: impl SymbolTable + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    FileViewService::new(instruments, dictionaries, elements, symbols)
}
