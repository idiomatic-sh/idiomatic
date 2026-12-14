//! Bind the worker's recorder and its typed relation readers.

use super::interface::{FillsServicePort, RelationReadersServicePort};

/// Construct a single dispatcher for the lifetime of this worker.
pub(crate) fn new<I, R>(instruments: I, readers: R) -> impl FillsServicePort<I>
where
    I: ryo_language::Instruments,
    R: RelationReadersServicePort<I>,
{
    super::service::FillsService::new(instruments, readers)
}
