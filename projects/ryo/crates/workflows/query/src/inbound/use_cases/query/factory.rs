//! Bind caller-selected execution engine and recorder ports into `QueryUseCaseImpl`.

use super::interface::QueryUseCase;
use super::use_case::QueryUseCaseImpl;
use instrumentation::Instruments;
use ryo_engine::execute::interface::ExecuteServicePort;

/// Construct the batch query use-case service.
pub(crate) fn new(
    engine: impl ExecuteServicePort,
    instruments: impl Instruments,
) -> impl QueryUseCase {
    QueryUseCaseImpl::new(engine, instruments)
}
