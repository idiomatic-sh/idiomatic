//! Construct the component behind its contract.

/// Bind the worker's inputs for all files.
pub(crate) fn new<I, C>(instruments: I, grammar: C) -> impl super::interface::FileViewServicePort<I>
where
    I: ryo_language::Instruments,
    C: ryo_language::walk::interface::SyntaxServicePort + Clone + Send + Sync + 'static,
{
    super::service::FileViewService::new(instruments, grammar)
}
