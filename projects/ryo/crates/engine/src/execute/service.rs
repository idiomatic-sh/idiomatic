//! Measured zero-copy execution service delegating to an injected `DirectMatchServicePort`.

use super::constants::{
    EXECUTE_AND_EXTRACT_POINT, EXECUTE_POINT, EXECUTE_PROFILED_POINT, EXTRACT_ROWS_POINT,
};
use super::interface::ExecuteServicePort;
use super::types::{ExecutePoint, FileHits, FileInput};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectProgram, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome, ProfileSink,
};

impl From<ExecutePoint> for PointName {
    fn from(point: ExecutePoint) -> Self {
        match point {
            ExecutePoint::Execute => instrumentation::point_literal(EXECUTE_POINT),
            ExecutePoint::ExecuteProfiled => instrumentation::point_literal(EXECUTE_PROFILED_POINT),
            ExecutePoint::ExtractRows => instrumentation::point_literal(EXTRACT_ROWS_POINT),
            ExecutePoint::ExecuteAndExtract => {
                instrumentation::point_literal(EXECUTE_AND_EXTRACT_POINT)
            }
        }
    }
}

/// Execute a bound compiled structural program through an injected `DirectMatchServicePort`.
#[derive(Debug)]
pub(super) struct ExecuteService<M, I> {
    /// Compiled structural program bound once at construction.
    program: DirectProgram,
    /// Injected direct-match operator executor.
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

    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::Execute), || {
                self.direct_match
                    .execute(&self.program, FileContext::from(file.path), file.source)
                    .map(|hits| FileHits { hits })
            })
    }

    fn execute_profiled(
        &mut self,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteProfiled), || {
                self.direct_match
                    .execute_profiled(
                        &self.program,
                        FileContext::from(file.path),
                        file.source,
                        profile,
                    )
                    .map(|hits| FileHits { hits })
            })
    }

    fn extract_rows(
        &mut self,
        extract: &ExtractProgram,
        file: FileInput<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExtractRows), || {
                self.direct_match.extract_rows(
                    extract,
                    FileContext::from(file.path),
                    file.source,
                    out,
                )
            })
    }

    fn execute_and_extract(
        &mut self,
        extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteAndExtract), || {
                self.direct_match.execute_and_extract(
                    &self.program,
                    extract,
                    FileContext::from(file.path),
                    file.source,
                    profile,
                    rows_out,
                )
            })
    }
}
