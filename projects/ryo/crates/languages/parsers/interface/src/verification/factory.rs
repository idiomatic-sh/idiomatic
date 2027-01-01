//! Component factory constructing the measured parser invariant verification service.

use super::interface::VerificationServicePort;
use super::service::VerificationService;
use crate::parser::interface::ParserServicePort;
use instrumentation::Instruments;

/// Construct the parser invariant verification service bound to `instruments` and `parser`.
#[must_use = "use the constructed verification service to verify parser invariants"]
pub(crate) fn new<P>(instruments: impl Instruments, parser: P) -> impl VerificationServicePort
where
    P: ParserServicePort + Send + Sync,
{
    VerificationService::new(instruments, parser)
}
