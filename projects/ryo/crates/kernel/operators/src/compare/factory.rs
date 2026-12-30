//! Construct the canonical Stage-2 comparison compiler and executor.

use super::concepts::compare_compiler::interface::CompareCompilerServicePort;
use super::concepts::compare_executor::interface::CompareExecutorServicePort;
use super::interface::CompareServicePort;
use super::service::CompareService;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort;
use instrumentation::Instruments;

/// Bind caller-selected compiler, compare-compiler, compare-executor, and instrumentation into the Stage-2 comparison service.
#[must_use = "use the compare service to compile and execute Stage-2 comparison plans"]
pub fn new<C, CC, CE, I>(
    compiler: C,
    compare_compiler: CC,
    compare_executor: CE,
    instruments: I,
) -> impl CompareServicePort
where
    C: CompilerServicePort,
    CC: CompareCompilerServicePort,
    CE: CompareExecutorServicePort,
    I: Instruments,
{
    CompareService::new(compiler, compare_compiler, compare_executor, instruments)
}
