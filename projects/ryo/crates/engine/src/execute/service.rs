//! Measured zero-copy execution service delegating to an injected `DirectMatchServicePort`.

use super::constants::EXECUTE_AND_EXTRACT_POINT;
use super::interface::ExecuteServicePort;
use super::types::{ExecutePoint, FileInput};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome,
};
use ryo_operators::direct_match::types::DirectExtractPlan;

impl From<ExecutePoint> for PointName {
    fn from(point: ExecutePoint) -> Self {
        match point {
            ExecutePoint::ExecuteAndExtract => {
                instrumentation::point_literal(EXECUTE_AND_EXTRACT_POINT)
            }
        }
    }
}

/// Per-worker executor for a bound compiled structural program through an injected `DirectMatchServicePort`.
#[derive(Debug)]
pub(super) struct ExecuteService<M, I> {
    /// Compiled structural program bound once at construction.
    program: DirectProgram,
    /// Per-worker injected direct-match operator executor owning reusable scratch buffers.
    direct_match: M,
    /// Worker instrumentation selected at composition.
    instruments: I,
}

impl<M: DirectMatchServicePort, I: Instruments> ExecuteService<M, I> {
    /// Bind the compiled program, direct-match executor, and instrumentation recorder.
    pub(super) const fn new(program: DirectProgram, direct_match: M, instruments: I) -> Self {
        Self {
            program,
            direct_match,
            instruments,
        }
    }
}

impl<M: DirectMatchServicePort, I: Instruments> ExecuteServicePort for ExecuteService<M, I> {
    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::from(&self.program)
    }

    fn execute_and_extract(
        &mut self,
        extract: DirectExtractPlan<'_>,
        file: FileInput<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteAndExtract), || {
                self.direct_match.execute_and_extract(
                    &self.program,
                    extract,
                    FileContext::from(file.path),
                    file.source,
                )
            })
    }

    fn execute_and_extract_profiled(
        &mut self,
        extract: DirectExtractPlan<'_>,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteAndExtract), || {
                self.direct_match.execute_and_extract_profiled(
                    &self.program,
                    extract,
                    FileContext::from(file.path),
                    file.source,
                    profile,
                )
            })
    }
}
