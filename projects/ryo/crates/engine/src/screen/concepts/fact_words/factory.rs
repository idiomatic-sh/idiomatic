//! Bind the fact words pass to its caller-selected dependencies.
use super::interface::FactWordsServicePort;
use super::service::FactWordsService;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use instrumentation::Instruments;

/// Construct the configured fact words pass.
pub fn new<I>(
    patterns: impl WordPatternsServicePort,
    instruments: I,
) -> impl FactWordsServicePort<Recorder = I>
where
    I: Instruments,
{
    FactWordsService::new(patterns, instruments)
}
