//! Measured zero-copy stateless execution service delegating to an injected `DirectMatchServicePort`.

use super::constants::{
    EXECUTE_AND_EXTRACT_POINT, EXECUTE_POINT, EXECUTE_PROFILED_POINT, EXTRACT_ROWS_POINT,
};
use super::interface::ExecuteServicePort;
use super::types::{ExecutePoint, FileInput};
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{
    DirectHitSink, DirectProgram, ExecutionOptions, ExecutionProfile, ExtractPlan, FileContext,
    FileExecutionOutcome, ProfileSink, ScreenMode, StreamExecutionRequest,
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

/// Stateless executor for a bound compiled structural program through an injected `DirectMatchServicePort`.
#[derive(Debug)]
pub(super) struct ExecuteService<M, I> {
    /// Compiled structural program bound once at construction.
    program: DirectProgram,
    /// Stateless injected direct-match operator executor.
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
    type Scratch = M::Scratch;

    fn new_scratch(&self) -> Self::Scratch {
        self.direct_match.new_scratch()
    }

    fn new_profile(&self) -> ExecutionProfile {
        ExecutionProfile::from(&self.program)
    }

    fn execute(
        &self,
        scratch: &mut Self::Scratch,
        file: FileInput<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::Execute), || {
                self.direct_match.execute(
                    scratch,
                    &self.program,
                    FileContext::from(file.path),
                    file.source,
                    ScreenMode::Screened,
                )
            })
    }

    fn execute_profiled(
        &self,
        scratch: &mut Self::Scratch,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteProfiled), || {
                self.direct_match.execute_profiled(
                    scratch,
                    &self.program,
                    FileContext::from(file.path),
                    file.source,
                    profile,
                )
            })
    }

    fn extract_rows(
        &self,
        scratch: &mut Self::Scratch,
        extract: &ExtractProgram,
        file: FileInput<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExtractRows), || {
                self.direct_match.extract_rows(
                    scratch,
                    extract,
                    FileContext::from(file.path),
                    file.source,
                    out,
                )
            })
    }

    fn execute_and_extract(
        &self,
        scratch: &mut Self::Scratch,
        extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
    ) -> Result<FileExecutionOutcome, WalkError> {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteAndExtract), || {
                self.direct_match.execute_and_extract(
                    scratch,
                    &self.program,
                    extract,
                    FileContext::from(file.path),
                    file.source,
                    ExecutionOptions {
                        mode: ScreenMode::Screened,
                        profile,
                    },
                )
            })
    }

    fn execute_and_extract_streaming<H>(
        &self,
        scratch: &mut Self::Scratch,
        extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
        hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        H: DirectHitSink,
    {
        self.instruments
            .measure(PointName::from(ExecutePoint::ExecuteAndExtract), || {
                self.direct_match.execute_and_extract_streaming(
                    scratch,
                    StreamExecutionRequest {
                        program: &self.program,
                        extract,
                        file: FileContext::from(file.path),
                        source: file.source,
                        options: ExecutionOptions {
                            mode: ScreenMode::Screened,
                            profile,
                        },
                    },
                    hit_sink,
                )
            })
    }
}
