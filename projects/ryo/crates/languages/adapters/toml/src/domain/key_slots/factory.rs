//! Construct the worker's key table operations.
/// Measure key-table clearing with the selected kit.
pub(crate) fn new<I>(
    instruments: I,
) -> impl super::interface::KeySlotsServicePort + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
{
    super::service::KeySlotsService::new(instruments)
}
