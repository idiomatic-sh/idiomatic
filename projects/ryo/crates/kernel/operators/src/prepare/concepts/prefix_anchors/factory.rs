//! Select syntax anchors for prefix compilation.
use super::interface::PrefixAnchorsServicePort;
use super::service::PrefixAnchorsService;
use crate::prepare::concepts::prefix_fields::interface::PrefixFieldsServicePort;
use instrumentation::Instruments;

/// Construct the anchors stage with the caller's dependencies.
pub fn new<I, F>(instruments: I, fields: F) -> impl PrefixAnchorsServicePort + Clone
where
    I: Instruments,
    F: PrefixFieldsServicePort + Clone,
{
    PrefixAnchorsService::new(instruments, fields)
}
