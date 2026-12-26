//! Factory for the measured direct-match pack compiler.

use super::interface::CompilerServicePort;
use super::service::CompilerService;
use instrumentation::Instruments;

/// Construct a measured `CompilerServicePort`.
pub fn new<I: Instruments>(instruments: I) -> impl CompilerServicePort {
    CompilerService::new(instruments)
}
