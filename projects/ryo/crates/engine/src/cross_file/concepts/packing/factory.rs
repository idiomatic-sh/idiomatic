//! Bind the caller's instrumentation to column packing.
use super::{interface::PackingServicePort, service::PackingService};
use instrumentation::Instruments;
/// Bind measurement before opening a transfer.
pub fn new(kit: impl Instruments) -> impl PackingServicePort {
    PackingService::new(kit)
}
