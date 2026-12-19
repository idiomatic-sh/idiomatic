//! Select the bounded JSON storage policy.
use super::interface::BuffersServicePort;
use super::service::BuffersService;
use crate::domain::file_view::types::JsonScratch;
use ryo_language::Instruments;
/// Bind a reset policy and its recorder to a worker's own storage.
pub(crate) fn new(instruments: impl Instruments, state: JsonScratch) -> impl BuffersServicePort {
    BuffersService::new(instruments, state)
}
