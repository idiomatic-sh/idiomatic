//! Construct a worker's field classifier from the selected grammar.
use super::interface::FieldsServicePort;
use super::service::FieldsService;
use crate::domain::labels::interface::LabelsServicePort;
use ryo_language::Instruments;

/// Use one worker's grammar and recorder for all its files.
pub(crate) fn new<I>(
    instruments: I,
    labels: impl LabelsServicePort<Instruments = I> + Clone + Send + Sync,
) -> impl FieldsServicePort<Instruments = I> + Clone + Send + Sync
where
    I: Instruments,
{
    FieldsService::new(instruments, labels)
}
