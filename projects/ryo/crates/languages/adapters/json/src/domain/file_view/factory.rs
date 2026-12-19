//! Construct the component behind its contract.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;

/// Bind the worker's inputs for all files.
pub(crate) fn new<I, C>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    grammar: C,
) -> impl FileViewServicePort<Instruments = I>
where
    I: Instruments,
    C: SyntaxServicePort + Clone + Send + Sync + 'static,
{
    FileViewService::new(instruments, dictionaries, grammar)
}
