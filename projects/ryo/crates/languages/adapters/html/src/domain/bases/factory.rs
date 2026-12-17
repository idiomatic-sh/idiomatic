//! Construct the document URL resolver.
use super::interface::BasesServicePort;
use super::service::BasesService;
use ryo_language::Instruments;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;
/// Bind the two selected URL policies to the worker.
pub(crate) fn new<I, T, B>(
    instruments: I,
    links: T,
    base: B,
) -> impl BasesServicePort + Send + Sync + 'static
where
    I: Instruments,
    T: Targets + Send + Sync + 'static,
    B: Targets + Send + Sync + 'static,
{
    BasesService::new(instruments, links, base)
}
