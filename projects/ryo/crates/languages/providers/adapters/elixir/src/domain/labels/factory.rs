//! Factory constructing the Elixir field-name vocabulary service.

use super::interface::LabelsServicePort;
use super::service::LabelsService;
use ryo_language::Instruments;

/// Construct an ordered Elixir field-name vocabulary service.
pub(crate) const fn new<I>(instruments: I) -> impl LabelsServicePort + Clone
where
    I: Instruments,
{
    LabelsService::new(instruments)
}
