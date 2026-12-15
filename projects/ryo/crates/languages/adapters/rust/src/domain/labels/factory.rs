//! Bind the Rust grammar's vocabulary to one worker.

use super::interface::LabelsServicePort;

/// Select the recorder used when this worker publishes field names.
pub(crate) fn new<I>(
    instruments: I,
) -> impl LabelsServicePort<Instruments = I> + Clone + Send + Sync
where
    I: ryo_language::Instruments,
{
    super::service::LabelsService::new(instruments)
}
