//! Install the recorder chosen by the binding owner.
use super::{interface::BindingMergeServicePort, service::BindingMergeService};
/// Construct the publisher before preparing any rule sets.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl BindingMergeServicePort {
    BindingMergeService::new(instruments)
}
