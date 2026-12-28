//! Construct the Bash `SyntaxServicePort`.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::labels::interface::LabelsServicePort;
use ryo_language::Instruments;

/// Construct a Bash grammar vocabulary publisher bound to `instruments` and `labels`.
pub(crate) fn new<I, L>(instruments: I, labels: L) -> impl SyntaxServicePort + Clone
where
    I: Instruments,
    L: LabelsServicePort + Clone,
{
    SyntaxService::new(instruments, labels)
}
