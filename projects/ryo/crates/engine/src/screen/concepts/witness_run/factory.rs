//! Bind the witness pass to its caller-selected dependencies.
use super::interface::WitnessRunServicePort;
use instrumentation::Instruments;
/// Construct the configured witness pass.
pub(crate) fn new(
    guards: impl crate::ProbeServicePort,
    words: impl crate::screen::concepts::fact_words::interface::FactWordsServicePort,
    instruments: impl Instruments,
) -> impl WitnessRunServicePort {
    super::service::WitnessRunService::new(guards, words, instruments)
}
