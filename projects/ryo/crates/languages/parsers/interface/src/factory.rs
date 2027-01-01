//! Public crate factory constructing the top-level parser contract verification service.

use crate::parser::interface::ParserServicePort;
use crate::verification::interface::VerificationServicePort;
use instrumentation::Instruments;

/// Construct the canonical parser contract verification service bound to `instruments` and `parser`.
#[must_use = "use the constructed verification service to verify parser invariants"]
pub fn new<P>(instruments: impl Instruments, parser: P) -> impl VerificationServicePort
where
    P: ParserServicePort + Send + Sync,
{
    crate::verification::factory::new(instruments, parser)
}
