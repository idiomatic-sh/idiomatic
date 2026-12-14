//! Bind a walked file's traversal and recorder.

use super::interface::FileViewServicePort;
use ryo_language::{ElementReads, Instruments, SymbolTable};

/// Build the shared file view for this Rust worker.
pub(crate) fn new(
    instruments: impl Instruments,
    elements: impl ElementReads + Clone + Send + Sync,
    symbols: impl SymbolTable + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync {
    super::service::FileViewService::new(instruments, elements, symbols)
}
