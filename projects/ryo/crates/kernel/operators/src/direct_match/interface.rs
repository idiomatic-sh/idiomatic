//! Direct-pull execution contract for `direct_match`.

use super::schema::{DirectHit, DirectProgram, ExecutionProfile, FileContext};
use crate::direct_walk::schema::WalkAction;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, NameText};

/// Execute a compiled `DirectProgram` over directories and files using `direct_walk`.
pub trait DirectMatchServicePort {
    /// Gate an entire directory subtree before reading any files inside it.
    ///
    /// # Errors
    /// Propagates evaluation refusal.
    fn enter_directory(
        &self,
        program: &DirectProgram,
        directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError>;

    /// Execute `program` against one file, skipping parsing whenever path or literal gates reject it.
    ///
    /// # Errors
    /// Propagates parser, tree, or policy failures.
    fn execute(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<DirectHit>, WalkError>;

    /// Execute `program` against one file and accumulate pure RyoQL execution counters into `profile`.
    ///
    /// # Errors
    /// Propagates parser, tree, or policy failures.
    fn execute_profiled(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<Vec<DirectHit>, WalkError>;

    /// Execute `program` against one file and collect any parser syntax-error spans into `diagnostics`.
    ///
    /// # Errors
    /// Propagates parser, tree, or policy failures.
    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<DirectHit>, WalkError>;
}
