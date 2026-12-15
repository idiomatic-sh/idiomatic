//! Construct the document model resetter.
use super::interface::ModelServicePort;
use super::service::ModelService;
use crate::domain::key_slots::interface::KeySlotsServicePort;
use ryo_language::Instruments;
/// Retain the worker's instrumented key table operations.
pub(crate) fn new<I, K>(
    instruments: I,
    slots: K,
) -> impl ModelServicePort + Clone + Send + Sync + 'static
where
    I: Instruments,
    K: KeySlotsServicePort + Clone + Send + Sync + 'static,
{
    ModelService::new(instruments, slots)
}
