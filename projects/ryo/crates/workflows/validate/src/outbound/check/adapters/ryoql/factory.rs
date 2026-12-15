//! Builds the `check` port adapters by constructor injection.

use super::adapter::CheckRyoqlAdapter;
use crate::outbound::check::interface::CheckOutboundPort;
use instrumentation::Instruments;
use ryo_ryoql::Check;

/// Wraps RyoQL's check service as the `check` port. The caller chooses the worker and recorder.
#[must_use = "Pass the check port into the validation factory."]
pub(crate) fn new<C, I>(check: C, kit: I) -> impl CheckOutboundPort
where
    C: Check,
    I: Instruments,
{
    CheckRyoqlAdapter::new(check, kit)
}
