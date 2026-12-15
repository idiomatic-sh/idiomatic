//! Bind a walked file's traversal and recorder.

use super::interface::FileViewServicePort;
use ryo_language::{ElementReads, Instruments, SymbolTable};

/// Build the shared file view for this Rust worker.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    elements: impl ElementReads + Clone + Send + Sync,
    symbols: impl SymbolTable + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    super::service::FileViewService::new(instruments, dictionaries, elements, symbols)
}
