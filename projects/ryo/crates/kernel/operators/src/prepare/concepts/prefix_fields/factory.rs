//! Select syntax fields for prefix compilation.
use super::interface::PrefixFieldsServicePort;
use super::service::PrefixFieldsService;
use instrumentation::Instruments;

/// Construct the fields stage with the caller's dependencies.
pub fn new<I>(instruments: I) -> impl PrefixFieldsServicePort + Clone
where
    I: Instruments,
{
    PrefixFieldsService::new(instruments)
}
