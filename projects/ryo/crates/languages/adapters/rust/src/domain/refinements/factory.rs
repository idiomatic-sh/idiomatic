//! Bind declaration spellings to one Rust worker.
use super::interface::RefinementsServicePort;
use super::service::RefinementsService;
use ryo_language::Instruments;

/// Use the worker's recorder for all refinement lookups.
pub(crate) fn new<I>(
    instruments: I,
) -> impl RefinementsServicePort<Instruments = I> + Clone + Send + Sync
where
    I: Instruments,
{
    RefinementsService::new(instruments)
}
