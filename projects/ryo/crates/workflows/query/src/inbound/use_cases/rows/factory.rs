//! Bind row projection, memory checks and the selected pipeline.

use super::interface::RowsUseCase;
use super::types::RowsProjection;
use super::use_case::RowsUseCaseImpl;
use crate::application::pipeline::interface::PipelineServicePort;
use crate::domain::decode::service::RowProjector;
use crate::{MemoryOutboundPort, QueryHeadingsOutboundPort};
use instrumentation::Instruments;

/// Retain one projection and its memory probe for the session.
#[must_use = "invoke the rows use case"]
pub(crate) fn new<I>(
    pipeline: impl PipelineServicePort,
    memory: impl MemoryOutboundPort,
    headings: impl QueryHeadingsOutboundPort,
    projector: RowProjector<I>,
    instruments: I,
) -> impl RowsUseCase
where
    I: Instruments,
{
    RowsUseCaseImpl {
        pipeline,
        memory,
        projection: RowsProjection {
            headings,
            projector,
            instruments,
        },
    }
}
