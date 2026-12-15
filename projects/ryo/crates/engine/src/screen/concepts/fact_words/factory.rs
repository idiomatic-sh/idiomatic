//! Bind the fact words pass to its caller-selected dependencies.
use super::interface::FactWordsServicePort;
use instrumentation::Instruments;
/// Construct the configured fact words pass.
pub(crate) fn new(instruments: impl Instruments) -> impl FactWordsServicePort {
    super::service::FactWordsService::new(instruments)
}
