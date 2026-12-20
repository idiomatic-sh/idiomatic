//! Bind a walked file's traversal and recorder.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::interface::SpellingServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;

/// Build the shared file view for this Rust worker.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    elements: impl Columns + Clone + Send + Sync,
    symbols: impl SpellingServicePort + Clone + Send + Sync,
) -> impl FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    FileViewService::new(instruments, dictionaries, elements, symbols)
}
