//! Bind the fact words pass to its caller-selected dependencies.
use super::interface::FactWordsServicePort;
use super::service::FactWordsService;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use instrumentation::Instruments;

/// Construct the configured fact words pass.
pub fn new(
    patterns: impl WordPatternsServicePort,
    instruments: impl Instruments,
) -> impl FactWordsServicePort {
    FactWordsService::new(patterns, instruments)
}
