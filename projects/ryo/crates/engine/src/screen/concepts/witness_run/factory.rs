//! Bind the witness pass to its caller-selected dependencies.
use super::interface::WitnessRunServicePort;

use super::service::WitnessRunService;
use crate::screen::concepts::fact_words::interface::FactWordsServicePort;
use crate::screen::concepts::probe::interface::ProbeServicePort;
use instrumentation::Instruments;

/// Construct the configured witness pass.
pub fn new<I>(
    guards: impl ProbeServicePort,
    words: impl FactWordsServicePort,
    instruments: I,
) -> impl WitnessRunServicePort<Recorder = I>
where
    I: Instruments,
{
    WitnessRunService::new(guards, words, instruments)
}
