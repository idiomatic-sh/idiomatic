//! Bind the selected language provider to the declaration resolver.

use super::interface::ValidationLanguagesServicePort;
use super::service::ValidationLanguagesService;
use instrumentation::Instruments;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;

/// Resolve schemas and vocabularies using the edge's recorder.
pub(crate) const fn new<I>(
    language: impl LanguagePortServicePort<Instruments = I>,
    instruments: I,
) -> impl ValidationLanguagesServicePort<Instruments = I>
where
    I: Instruments,
{
    ValidationLanguagesService::new(language, instruments)
}
