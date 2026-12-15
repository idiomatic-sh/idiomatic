//! Configure a measured tree component.
use super::{interface::TreeTextServicePort, service::TreeTextService};
/// Bind a worker's measurement kit.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl TreeTextServicePort {
    TreeTextService::new(instruments)
}
