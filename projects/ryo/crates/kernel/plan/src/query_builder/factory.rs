//! Construct the canonical typed Query Builder with caller-selected core and instruments.

use super::concepts::builder::interface::BuilderServicePort;
use super::interface::QueryBuilderServicePort;
use super::service::QueryBuilderService;
use instrumentation::Instruments;

/// Construct the typed Query Builder backed by the injected builder core.
#[must_use = "use the query builder to lower typed QuerySpec and MultiQuerySpec inputs into canonical plans"]
pub fn new(
    core: impl BuilderServicePort,
    instruments: impl Instruments,
) -> impl QueryBuilderServicePort {
    QueryBuilderService::new(core, instruments)
}
