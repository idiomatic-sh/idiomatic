//! Select row grouping and projection deduplication for a worker.
use super::interface::RowGroupsServicePort;
use super::service::RowGroupsService;
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use instrumentation::Instruments;

/// Retain one recorder across aggregation, membership checks and projection.
pub fn new<I>(
    instruments: I,
) -> impl RowGroupsServicePort<Kit = I> + ProjectionBindingServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    RowGroupsService::new(instruments)
}
