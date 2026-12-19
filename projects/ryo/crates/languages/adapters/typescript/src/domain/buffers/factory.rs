//! Bind the recorder before the parser is opened.
use super::interface::BuffersServicePort;
use super::service::BuffersService;
use ryo_language::Instruments;
/// Select the worker's reset policy.
pub(crate) fn new(instruments: impl Instruments) -> impl BuffersServicePort {
    BuffersService::new(instruments)
}
