//! Factory for the Haskell grammar vocabulary publisher.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::labels::interface::LabelsServicePort;
use ryo_language::Instruments;

/// Construct the Haskell grammar vocabulary service.
pub(crate) fn new<I, L>(instruments: I, labels: L) -> impl SyntaxServicePort + Clone
where
    I: Instruments,
    L: LabelsServicePort + Clone,
{
    SyntaxService::new(instruments, labels)
}
