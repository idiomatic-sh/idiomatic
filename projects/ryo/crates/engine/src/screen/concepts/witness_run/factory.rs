//! Bind the witness pass to its caller-selected dependencies.
use super::interface::WitnessRunServicePort;
use super::service::WitnessRunService;
use crate::ProbeServicePort;
use crate::screen::concepts::fact_words::interface::FactWordsServicePort;
use instrumentation::Instruments;

/// Construct the configured witness pass.
pub(crate) fn new(
    guards: impl ProbeServicePort,
    words: impl FactWordsServicePort,
    instruments: impl Instruments,
) -> impl WitnessRunServicePort {
    WitnessRunService::new(guards, words, instruments)
}
