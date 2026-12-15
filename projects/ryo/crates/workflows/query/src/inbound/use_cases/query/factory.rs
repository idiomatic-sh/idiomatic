//! Bind a query operation to the selected pipeline.

use super::interface::QueryUseCase;
use super::use_case::QueryUseCaseImpl;
use crate::application::pipeline::interface::PipelineServicePort;
use instrumentation::Instruments;

/// Retain the session and its recorder across batches.
#[must_use = "invoke the query use case"]
pub(crate) fn new(
    pipeline: impl PipelineServicePort,
    instruments: impl Instruments,
) -> impl QueryUseCase {
    QueryUseCaseImpl {
        pipeline,
        instruments,
    }
}
