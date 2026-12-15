//! Construct the document URL resolver.
/// Bind the two selected URL policies to the worker.
pub(crate) fn new<I, T, B>(
    instruments: I,
    links: T,
    base: B,
) -> impl super::interface::BasesServicePort + Send + Sync + 'static
where
    I: ryo_language::Instruments,
    T: ryo_language::Targets + Send + Sync + 'static,
    B: ryo_language::Targets + Send + Sync + 'static,
{
    super::service::BasesService::new(instruments, links, base)
}
