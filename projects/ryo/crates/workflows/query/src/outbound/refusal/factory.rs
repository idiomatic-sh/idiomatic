//! Constructor-injection factory for `refusal` port adapters.

use super::adapters::unspanned::adapter::RefusalUnspannedAdapter;
use super::interface::RefusalPort;
use instrumentation::Instruments;

/// Builds the fallback refusal adapter that always answers [`super::types::Refusal::Unspanned`].
#[must_use = "use the constructed unspanned refusal adapter as a RefusalPort"]
pub fn unspanned<I>(kit: I) -> impl RefusalPort
where
    I: Instruments,
{
    RefusalUnspannedAdapter::new(kit)
}
