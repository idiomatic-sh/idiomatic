//! Bind the Rust grammar's vocabulary to one worker.
use super::interface::LabelsServicePort;
use super::service::LabelsService;
use ryo_language::Instruments;

/// Select the recorder used when this worker publishes field names.
pub(crate) fn new<I>(
    instruments: I,
) -> impl LabelsServicePort<Instruments = I> + Clone + Send + Sync
where
    I: Instruments,
{
    LabelsService::new(instruments)
}
