//! Construct the document model resetter.
/// Retain the worker's instrumented key table operations.
pub(crate) fn new<I, K>(
    instruments: I,
    slots: K,
) -> impl super::interface::ModelServicePort + Clone + Send + Sync + 'static
where
    I: ryo_language::Instruments,
    K: crate::domain::key_slots::interface::KeySlotsServicePort + Clone + Send + Sync + 'static,
{
    super::service::ModelService::new(instruments, slots)
}
