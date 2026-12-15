//! Install the recorder chosen by the binding owner.
use super::{interface::MergeServicePort, service::MergeService};
/// Construct the publisher before preparing any rule sets.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl MergeServicePort {
    MergeService::new(instruments)
}
