//! Bind the selected vocabulary dictionary and the registration recorder.
use super::service::AuthorService;
use crate::walk::interface::AuthorServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Select the service that publishes the base spelling dictionary.
pub(crate) fn new<I, D>(dictionaries: D, instruments: I) -> impl AuthorServicePort
where
    I: Instruments,
    D: InternServicePort<Instruments = I>,
{
    AuthorService::new(dictionaries, instruments)
}
