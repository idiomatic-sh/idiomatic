//! Factory constructing the Elixir syntax vocabulary service.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::labels::interface::LabelsServicePort;
use ryo_language::Instruments;

/// Construct an Elixir grammar vocabulary service.
pub(crate) const fn new<I, L>(instruments: I, labels: L) -> impl SyntaxServicePort + Clone
where
    I: Instruments,
    L: LabelsServicePort + Clone,
{
    SyntaxService::new(instruments, labels)
}
