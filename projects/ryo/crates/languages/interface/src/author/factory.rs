//! Bind the selected vocabulary dictionary and the registration recorder.
use super::service::AuthorService;
use crate::walk::interface::AuthorServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Select the service that publishes the base spelling dictionary.
pub(crate) fn new<'a, I, D>(dictionaries: &'a D, instruments: &'a I) -> impl AuthorServicePort + 'a
where
    I: Instruments,
    D: InternServicePort<Instruments = I>,
{
    AuthorService::new(dictionaries, instruments)
}
