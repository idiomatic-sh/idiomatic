//! Bind a walked file's traversal and recorder.

use super::interface::FileViewServicePort;
use ryo_language::{ElementReads, Instruments, SymbolTable};

/// Build the shared file view for this Rust worker.
pub(crate) fn new(
    instruments: impl Instruments,
    dictionaries: impl ryo_language::Dictionaries,
    elements: impl ElementReads + Clone + Send + Sync,
    symbols: impl SymbolTable + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync {
    super::service::FileViewService::new(instruments, dictionaries, elements, symbols)
}
