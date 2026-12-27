//! Factory for the measured direct-match pack compiler.

use super::interface::CompilerServicePort;
use super::service::CompilerService;
use instrumentation::Instruments;

/// Construct a measured `CompilerServicePort`.
pub fn new<I>(instruments: I) -> impl CompilerServicePort
where
    I: Instruments,
{
    CompilerService::new(instruments)
}
