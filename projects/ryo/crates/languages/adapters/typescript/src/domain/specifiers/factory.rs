//! Select the project policies for specifiers.
use super::interface::SpecifiersServicePort;
use super::service::SpecifiersService;
use ryo_language::Instruments;

/// Construct this service with the caller's recorder and policies.
pub(crate) fn new<I>(instruments: I) -> impl SpecifiersServicePort
where
    I: Instruments,
{
    SpecifiersService::new(instruments)
}
