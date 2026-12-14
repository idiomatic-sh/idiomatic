//! Builds the `check` port adapters by constructor injection.

use super::adapters::ryoql::adapter::CheckRyoqlAdapter;
use crate::outbound::check::interface::CheckOutboundPort;
use instrumentation::Instruments;
use ryo_ryoql::Check;

/// Wraps RyoQL's check service as the `check` port; the edge calls it once.
#[must_use = "Pass the check port into the validation factory."]
pub fn ryoql<C, I>(check: C, kit: I) -> impl CheckOutboundPort
where
    C: Check + 'static,
    I: Instruments,
{
    CheckRyoqlAdapter::new(check, kit)
}
