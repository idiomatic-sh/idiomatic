//! Direct-pull execution contract for `direct_match`.

use super::schema::{
    DirectHit, DirectProgram, ExecutionProfile, ExtractPlan, FileContext, FileExecutionOutcome,
    ProfileSink,
};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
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

    /// Extract Stage-1 summary rows for `program` from one file (zero cost when `program` is empty).
    ///
    /// # Errors
    /// Propagates parser, tree, rejection, or evaluator failures (never turns rejected syntax into `Ok(())`).
    fn extract_rows(
        &mut self,
        program: &ExtractProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        out: &mut Vec<ExtractedRow>,
    ) -> Result<(), WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE provider session and ONE
    /// measured pass, preserving honest `SyntaxAcceptance`, emitted findings, extracted rows, and
    /// collected syntax/semantic diagnostics.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures; syntax rejection is preserved honestly
    /// on `FileExecutionOutcome::acceptance` without clearing findings or diagnostics.
    fn execute_and_extract(
        &mut self,
        program: &DirectProgram,
        extract: ExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: ProfileSink<'_>,
        rows_out: &mut Vec<ExtractedRow>,
    ) -> Result<FileExecutionOutcome, WalkError>;
}
