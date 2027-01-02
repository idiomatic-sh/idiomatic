//! Factory constructing a profiled [`FlatTreeValidatorServicePort`].

use super::interface::FlatTreeValidatorServicePort;
use super::service::FlatTreeValidatorService;
use instrumentation::Instruments;

/// Construct a stateless profiled flat-tree validator service binding `instruments`.
#[must_use = "use the flat-tree validator to verify parsed flat preorder trees"]
pub fn new<I: Instruments>(instruments: I) -> impl FlatTreeValidatorServicePort {
    FlatTreeValidatorService::new(instruments)
}
