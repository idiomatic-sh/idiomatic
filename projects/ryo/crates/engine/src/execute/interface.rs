//! Execution engine contract for running a bound `DirectProgram` over files.

use super::types::{FileHits, FileInput};
use ryo_language::connection::errors::WalkError;
use ryo_operators::direct_match::schema::ExecutionProfile;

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
}
