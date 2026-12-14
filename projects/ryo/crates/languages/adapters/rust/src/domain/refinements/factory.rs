//! Bind declaration spellings to one Rust worker.

use super::interface::RefinementsServicePort;

/// Use the worker's recorder for all refinement lookups.
pub(crate) fn new<I>(
    instruments: I,
) -> impl RefinementsServicePort<Instruments = I> + Clone + Send + Sync
where
    I: ryo_language::Instruments,
{
    super::service::RefinementsService::new(instruments)
}
