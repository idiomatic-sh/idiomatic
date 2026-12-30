//! Profiled Stage-2 comparison and Stage-1 extraction compiler service implementation.

use super::super::super::errors::CompareCompileError;
use super::super::super::schema::CompareProgram;
use super::interface::CompareCompilerServicePort;
use super::types::PreparedExtractPack;
use instrumentation::{Instruments, PointName};
use ryo_language::ProviderCapabilities;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_plan::compare_plan::types::{ComparePlan, ExtractPlan};

mod clause;
mod expr;
mod extract;
mod extract_clause;
mod extract_col;
mod extract_regex;
mod join;
mod join_probe;
mod liveness;
mod pred;
mod program;
mod tuple_key;

/// Measured implementation of `CompareCompilerServicePort`.
pub(super) struct CompareCompilerService<L, I> {
    /// Compare lowerer service supplying scalar equi-join classification and glob compilation.
    compare_lower: L,
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Bind caller compare lowerer and instrumentation into the comparison compiler service.
    pub(super) const fn new(compare_lower: L, instruments: I) -> Self {
        Self {
            compare_lower,
            instruments,
        }
    }
}

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerServicePort
    for CompareCompilerService<L, I>
{
    fn compile_program(
        &self,
        plans: &[ComparePlan],
    ) -> Result<CompareProgram, CompareCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                self.compile_program_inner(plans)
            })
    }

    fn prepare_extract_pack(
        &self,
        plan: &ExtractPlan,
        capabilities: ProviderCapabilities,
    ) -> Result<PreparedExtractPack, CompareCompileError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                extract::prepare_extract_pack(plan, capabilities)
            })
    }
}
