//! Construct the `admit` domain service behind its contract.

use super::interface::AdmitServicePort;
use super::service::AdmitService;
use instrumentation::Instruments;

/// Bind the selected measurement recorder for request admission.
#[must_use = "supply the constructed AdmitServicePort to dependent services"]
pub(crate) fn new<I>(instruments: I) -> impl AdmitServicePort + Clone
where
    I: Instruments,
{
    AdmitService::new(instruments)
}
