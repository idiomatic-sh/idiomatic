//! Select row grouping and projection deduplication for a worker.
use super::interface::RowGroupsServicePort;
use super::service::RowGroupsService;
use instrumentation::Instruments;

/// Retain one recorder across aggregation, membership checks and projection.
pub fn new<I>(instruments: I) -> impl RowGroupsServicePort<Kit = I> + Clone + Send + Sync
where
    I: Instruments,
{
    RowGroupsService::new(instruments)
}
