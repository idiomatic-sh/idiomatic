//! Constructor-injection factory for `query_headings` port adapters.

use super::adapters::empty::adapter::QueryHeadingsEmptyAdapter;
use super::interface::QueryHeadingsPort;
use instrumentation::Instruments;

/// Builds the fallback query-headings adapter verifying non-blank queries and answering an empty list.
#[must_use = "use the constructed empty query-headings adapter as a QueryHeadingsPort"]
pub fn empty<I>(kit: I) -> impl QueryHeadingsPort
where
    I: Instruments,
{
    QueryHeadingsEmptyAdapter::new(kit)
}
