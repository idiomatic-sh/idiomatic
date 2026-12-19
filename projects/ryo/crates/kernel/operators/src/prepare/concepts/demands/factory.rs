//! Collect physical demands using the selected literal dictionary.
use super::interface::DemandsServicePort;
use super::service::DemandsService;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Collect physical demands using the selected literal dictionary.
pub fn new<I, W>(dictionaries: W, instruments: I) -> impl DemandsServicePort
where
    I: Instruments,
    W: InternServicePort,
{
    DemandsService::new(dictionaries, instruments)
}
