//! Construct the unspanned adapter behind the refusal port.

use super::adapter::RefusalUnspannedAdapter;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the unspanned adapter.
#[must_use = "use the constructed refusal port"]
pub(crate) fn new<I>(instruments: I) -> impl RefusalOutboundPort
where
    I: Instruments,
{
    RefusalUnspannedAdapter::new(instruments)
}
