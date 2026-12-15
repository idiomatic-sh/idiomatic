//! Lower structural constraints into tree traversal checks.
use super::interface::PrefixProbesServicePort;
use super::service::PrefixProbesService;
use instrumentation::Instruments;

/// Borrow the worker context for one compilation.
pub(crate) fn new<I>(instruments: &I) -> impl PrefixProbesServicePort + Clone
where
    I: Instruments,
{
    PrefixProbesService::new(instruments)
}
