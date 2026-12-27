//! Execution engine contract for running a bound `DirectProgram` over files.

use super::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::schema::{ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::schema::{
    ExecutionProfile, ExtractPlan, FileExecutionOutcome, ProfileSink,
};

/// Execute a bound structural `DirectProgram` over individual files.
pub trait ExecuteServicePort {
    /// Allocate a fresh `ExecutionProfile` shaped for the bound program.
    fn new_profile(&self) -> ExecutionProfile;

    /// Execute the bound program against `file` without profiling counters.
    ///
    /// # Errors
    /// Propagates parser, tree, or policy failures.
    fn execute(&mut self, file: FileInput<'_>) -> Result<FileHits, WalkError>;

    /// Execute the bound program against `file`, accumulating RyoQL execution counters into `profile`.
    ///
    /// # Errors
    /// Propagates parser, tree, or policy failures.
    fn execute_profiled(
        &mut self,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileHits, WalkError>;

    /// Extract Stage-1 summary rows for `extract` against `file`, appending them into `out`.
    ///
    /// # Errors
    /// Propagates parser, tree, or policy failures.
    fn extract_rows(
        &mut self,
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
        &mut self,
        extract: ExtractPlan<'_>,
        file: FileInput<'_>,
        profile: ProfileSink<'_>,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError>;
}
