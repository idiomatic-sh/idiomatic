//! Select the bounded HTML storage policy.
use super::interface::BuffersServicePort;
use super::service::BuffersService;
use crate::domain::file_view::types::HtmlScratch;
use ryo_language::Instruments;
/// Bind a reset policy and its recorder to a worker's own storage.
pub(crate) fn new(instruments: impl Instruments, state: HtmlScratch) -> impl BuffersServicePort {
    BuffersService::new(instruments, state)
}
