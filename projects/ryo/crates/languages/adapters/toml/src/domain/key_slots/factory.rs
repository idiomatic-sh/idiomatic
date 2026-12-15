//! Construct the worker's key table operations.
use super::interface::KeySlotsServicePort;
use super::service::KeySlotsService;
use ryo_language::Instruments;
/// Measure key-table clearing with the selected kit.
pub(crate) fn new<I>(instruments: I) -> impl KeySlotsServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
{
    KeySlotsService::new(instruments)
}
