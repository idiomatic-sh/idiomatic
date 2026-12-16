//! Select row grouping and projection deduplication for a worker.
use super::interface::RowGroupsServicePort;
use super::service::RowGroupsService;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::unary_binding::interface::ProjectionOutput;
use instrumentation::Instruments;

/// Retain one recorder across aggregation, membership checks and projection.
pub fn new<I, P>(
    instruments: I,
    projection: P,
) -> impl RowGroupsServicePort<Kit = I> + ProjectionBinding<Output = P> + Clone + Send + Sync
where
    I: Instruments,
    P: ProjectionOutput + Clone + Send + Sync,
{
    RowGroupsService::new(instruments, projection)
}
