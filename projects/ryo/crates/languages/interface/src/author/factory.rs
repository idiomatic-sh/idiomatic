//! Bind the selected vocabulary dictionary and the registration recorder.
use super::interface::AuthorServicePort;
use super::service::AuthorService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Select the service that publishes the base spelling dictionary.
pub fn new<I, D>(
    dictionaries: D,
    instruments: I,
) -> impl AuthorServicePort<Dictionaries = D, Instruments = I>
where
    I: Instruments,
    D: InternServicePort<Instruments = I>,
{
    AuthorService::new(dictionaries, instruments)
}
