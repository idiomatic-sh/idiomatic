//! Construct the Bash `LabelsServicePort`.

use super::interface::LabelsServicePort;
use super::service::LabelsService;
use ryo_language::Instruments;

/// Construct a Bash field-name publisher bound to `instruments`.
pub(crate) fn new<I>(instruments: I) -> impl LabelsServicePort + Clone
where
    I: Instruments,
{
    LabelsService::new(instruments)
}
