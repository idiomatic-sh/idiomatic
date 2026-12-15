//! Select syntax patterns for prefix compilation.
use super::interface::PrefixPatternsServicePort;
use super::service::PrefixPatternsService;
use instrumentation::Instruments;
use ryo_symbols::lookup::interface::LookupServicePort;

/// Construct the patterns stage with the caller's dependencies.
pub fn new<I, W>(instruments: I, words: W) -> impl PrefixPatternsServicePort + Clone
where
    I: Instruments,
    W: LookupServicePort + Clone,
{
    PrefixPatternsService::new(instruments, words)
}
