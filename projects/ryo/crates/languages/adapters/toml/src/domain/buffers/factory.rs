//! Select the bounded TOML storage policy.
use super::interface::BuffersServicePort;
use super::service::BuffersService;
use crate::domain::file_view::types::WorkerScratch;
use ryo_language::Instruments;
/// Bind a reset policy and its recorder to a worker's own storage.
pub(crate) fn new<P>(
    instruments: impl Instruments,
    state: WorkerScratch<P>,
) -> impl BuffersServicePort<P>
where
    P: Send + 'static,
{
    BuffersService::new(instruments, state)
}
