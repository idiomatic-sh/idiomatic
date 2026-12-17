//! Bind the selected vocabulary dictionary and the registration recorder.
use super::interface::FixedWordsServicePort;
use super::service::FixedWordsService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Select the service that publishes the base spelling dictionary.
pub fn new<I, D>(dictionaries: D, instruments: I) -> impl FixedWordsServicePort
where
    I: Instruments,
    D: InternServicePort<Instruments = I>,
{
    FixedWordsService::new(dictionaries, instruments)
}
