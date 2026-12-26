//! Construct the Python `SyntaxServicePort`.

use super::interface::SyntaxServicePort;
use super::service::SyntaxService;
use crate::domain::labels::interface::LabelsServicePort;
use ryo_language::Instruments;

/// Construct a reusable `SyntaxServicePort` bound to `instruments` and `labels`.
pub(crate) fn new<I, L>(
    instruments: I,
    labels: L,
) -> impl SyntaxServicePort + Clone + Send + Sync
where
    I: Instruments,
    L: LabelsServicePort + Clone + Send + Sync + 'static,
{
    SyntaxService::new(instruments, labels)
}
