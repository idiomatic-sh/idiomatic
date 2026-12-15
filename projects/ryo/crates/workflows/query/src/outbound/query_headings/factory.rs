//! Constructor-injection factory for `query_headings` port adapters.

use super::interface::QueryHeadingsOutboundPort;
use instrumentation::Instruments;

/// Builds the fallback query-headings adapter verifying non-blank queries and answering an empty list.
#[must_use = "use the constructed empty query-headings adapter as a QueryHeadingsOutboundPort"]
pub fn empty<I>(kit: I) -> impl QueryHeadingsOutboundPort
where
    I: Instruments,
{
    super::adapters::empty::factory::new(kit)
}
