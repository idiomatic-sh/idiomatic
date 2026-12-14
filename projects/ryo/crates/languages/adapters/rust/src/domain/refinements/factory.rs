//! Bind declaration spellings to one Rust worker.

use super::interface::RefinementsServicePort;

/// Use the worker's recorder for all refinement lookups.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl RefinementsServicePort + Clone + Send + Sync {
    super::service::RefinementsService::new(instruments)
}
