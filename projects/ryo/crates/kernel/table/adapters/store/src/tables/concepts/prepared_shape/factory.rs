//! Bind prepared shape before opening the worker.
use super::interface::PreparedShapeServicePort;
use super::service::PreparedShapeService;
use instrumentation::Instruments;
/// Bind dependencies to intern table shapes for repeated writes.
pub(crate) fn new<I>(instruments: I) -> impl PreparedShapeServicePort
where
    I: Instruments,
{
    PreparedShapeService::new(instruments)
}
