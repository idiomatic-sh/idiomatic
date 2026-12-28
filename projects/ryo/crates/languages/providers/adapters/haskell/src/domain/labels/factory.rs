//! Factory for the Haskell field-name vocabulary service.

use super::interface::LabelsServicePort;
use super::service::LabelsService;
use ryo_language::Instruments;

/// Construct the Haskell field-name vocabulary service.
pub(crate) fn new<I>(instruments: I) -> impl LabelsServicePort + Clone
where
    I: Instruments,
{
    LabelsService::new(instruments)
}
