//! Bind a walked file's traversal and recorder.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;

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
