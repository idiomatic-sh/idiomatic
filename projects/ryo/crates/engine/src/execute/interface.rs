//! Stateful per-worker execution engine contract for running a bound `DirectProgram` over files.

use super::types::FileInput;
use ryo_language::connection::errors::WalkError;
use ryo_operators::direct_match::schema::{ExecutionProfile, FileExecutionOutcome};
use ryo_operators::direct_match::types::DirectExtractPlan;

/// Execute a bound structural `DirectProgram` over individual files using owned per-worker scratch.
pub trait ExecuteServicePort {
    /// Allocate a fresh `ExecutionProfile` shaped for the bound program.
    fn new_profile(&self) -> ExecutionProfile;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE provider session and ONE
    /// measured pass, preserving honest `SyntaxAcceptance`, emitted findings, extracted rows, and
    /// collected syntax/semantic diagnostics.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures; syntax rejection is reported honestly
    /// on `FileExecutionOutcome::acceptance` without clearing findings or diagnostics.
    fn execute_and_extract(
        &mut self,
        extract: DirectExtractPlan<'_>,
        file: FileInput<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE profiled provider session,
    /// accumulating pure RyoQL execution counters into `profile`.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures; syntax rejection is reported honestly
    /// on `FileExecutionOutcome::acceptance` without clearing findings or diagnostics.
    fn execute_and_extract_profiled(
        &mut self,
        extract: DirectExtractPlan<'_>,
        file: FileInput<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError>;
}
