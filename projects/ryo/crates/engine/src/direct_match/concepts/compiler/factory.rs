//! Factory for the `direct_match` pack compiler.

use super::interface::CompilerServicePort;
use super::service::CompilerService;
use instrumentation::Instruments;

/// Construct a measured `CompilerServicePort`.
pub(crate) fn new<I>(instruments: I) -> impl CompilerServicePort
where
    I: Instruments,
{
    CompilerService::new(instruments)
}
