//! Factory constructing the profiled [`DecodedServicePort`] for TypeScript numeric exactness.

use super::interface::DecodedServicePort;
use super::service::DecodedService;
use ryo_language::Instruments;

/// Construct a profiled `DecodedServicePort` binding `instruments`.
#[must_use = "use the decoded service to verify numeric literal exactness"]
pub(crate) fn new<I: Instruments>(
    instruments: I,
) -> impl DecodedServicePort + Clone + Send + Sync + 'static {
    DecodedService::new(instruments)
}
