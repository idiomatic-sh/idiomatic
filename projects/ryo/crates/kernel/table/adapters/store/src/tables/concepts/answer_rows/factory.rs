//! Bind answer rows before opening the worker.
use super::interface::AnswerRowsServicePort;
use super::service::AnswerRowsService;

use instrumentation::Instruments;
/// Bind dependencies to allocate located answer rows for publication.
pub(crate) fn new<I>(instruments: I) -> impl AnswerRowsServicePort
where
    I: Instruments,
{
    AnswerRowsService::new(instruments)
}
