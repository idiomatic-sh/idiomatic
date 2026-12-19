//! Bind the worker's recorder and its typed relation readers.
use super::interface::{FillsServicePort, RelationReadersServicePort};
use super::service::FillsService;
use ryo_language::Instruments;

/// Construct a single dispatcher for the lifetime of this worker.
pub(crate) fn new<I, R>(instruments: I, readers: R) -> impl FillsServicePort<I>
where
    I: Instruments,
    R: RelationReadersServicePort<I>,
{
    FillsService::new(instruments, readers)
}
