//! Construct a worker's source grammar summary.
use super::{interface::TreeWriteServicePort, service::TreeWriteService};
/// Bind the caller's measurements to one writer.
pub(crate) fn new(instruments: impl instrumentation::Instruments) -> impl TreeWriteServicePort {
    TreeWriteService::new(instruments)
}
