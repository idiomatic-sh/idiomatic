//! Constructor-injection factory for `refusal` port adapters.

use super::interface::RefusalOutboundPort;
use instrumentation::Instruments;

/// Builds the fallback refusal adapter that always answers [`super::types::Refusal::Unspanned`].
#[must_use = "use the constructed unspanned refusal adapter as a RefusalOutboundPort"]
pub fn unspanned<I>(kit: I) -> impl RefusalOutboundPort
where
    I: Instruments,
{
    super::adapters::unspanned::factory::new(kit)
}
