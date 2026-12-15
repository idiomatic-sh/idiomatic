//! Install the recorder chosen by the binding owner.
use super::interface::BindingMergeServicePort;
use super::service::BindingMergeService;
use instrumentation::Instruments;

/// Construct the publisher before preparing any rule sets.
pub(crate) fn new(instruments: impl Instruments) -> impl BindingMergeServicePort {
    BindingMergeService::new(instruments)
}
