//! Lower structural constraints into tree traversal checks.
use super::interface::PrefixProbesServicePort;
use super::service::PrefixProbesService;
use instrumentation::Instruments;

/// Record structural probe decisions with the supplied instruments.
pub fn new<I>(instruments: I) -> impl PrefixProbesServicePort + Clone
where
    I: Instruments,
{
    PrefixProbesService::new(instruments)
}
