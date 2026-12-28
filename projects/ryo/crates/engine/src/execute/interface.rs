//! Stateless execution engine contract for running a bound `DirectProgram` over files.

use super::types::FileInput;
use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::schema::{
    DirectHitSink, ExecutionProfile, ExtractPlan, FileExecutionOutcome, ProfileSink,
};

/// Execute a bound structural `DirectProgram` over individual files with caller-owned scratch.
pub trait ExecuteServicePort {
    /// Reusable per-worker execution scratch buffers.
    type Scratch;

    /// Allocate fresh reusable per-worker execution scratch buffers.
    fn new_scratch(&self) -> Self::Scratch;

    /// Allocate a fresh `ExecutionProfile` shaped for the bound program.
    fn new_profile(&self) -> ExecutionProfile;

    /// Execute the bound program against `file` without profiling counters.
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute(
        &self,
        scratch: &mut Self::Scratch,
        file: FileInput<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute the bound program against `file`, accumulating RyoQL execution counters into `profile`.
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_profiled(
        &self,
        scratch: &mut Self::Scratch,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Extract Stage-1 summary rows for `extract` against `file`, appending them into `out`.
    ///
    /// # Errors
    /// Propagates parser, tree, rejection, or evaluator failures.
    fn extract_rows(
        &self,
        scratch: &mut Self::Scratch,
        extract: &ExtractProgram,
        file: FileInput<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE provider session and ONE
    /// measured pass, preserving honest `SyntaxAcceptance`, emitted findings, extracted rows, and
    /// collected syntax/semantic diagnostics.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures; syntax rejection is reported honestly
    /// on `FileExecutionOutcome::acceptance` without clearing findings or diagnostics.
    fn execute_and_extract(
        &self,
        scratch: &mut Self::Scratch,
        extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE provider session,
    /// streaming bounded deduplicated mid-walk hit chunks directly into `hit_sink`.
    ///
    /// # Errors
    /// Propagates encoding, parser, evaluator, or sink failures; syntax rejection is reported
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_and_extract_streaming<H>(
        &self,
        scratch: &mut Self::Scratch,
        extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
        hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        H: DirectHitSink;
}
