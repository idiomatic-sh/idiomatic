//! Stateless direct-pull execution contract for `direct_match`.

use super::schema::{
    DirectHitSink, DirectProgram, ExecutionOptions, ExecutionProfile, ExtractPlan, FileContext,
    FileExecutionOutcome, ScreenMode, StreamExecutionRequest,
};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_walk::schema::WalkAction;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;

/// Stateless executor for a compiled `DirectProgram` over directories and files using `direct_walk`.
pub trait DirectMatchServicePort {
    /// Reusable per-worker scratch buffers (provider storage + walk runner scratch).
    type Scratch;

    /// Allocate fresh reusable per-worker scratch buffers.
    fn new_scratch(&self) -> Self::Scratch;

    /// Gate an entire directory subtree before reading any files inside it.
    ///
    /// # Errors
    /// Propagates evaluation refusal.
    fn enter_directory(
        &self,
        program: &DirectProgram,
        directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError>;

    /// Execute `program` against one file under `mode` (`Screened` skips parsing when gates reject;
    /// `Diagnosed` always opens the syntax tree to collect diagnostics).
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance` along with syntax-independent hits and diagnostics.
    fn execute(
        &self,
        scratch: &mut Self::Scratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        mode: ScreenMode,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute `program` against one file and accumulate pure RyoQL execution counters into `profile`.
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_profiled(
        &self,
        scratch: &mut Self::Scratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Extract Stage-1 summary rows for `program` from one file (zero cost when `program` is empty).
    ///
    /// # Errors
    /// Propagates parser, tree, rejection, or evaluator failures (never turns rejected syntax into `Ok(())`).
    fn extract_rows(
        &self,
        scratch: &mut Self::Scratch,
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
        &self,
        scratch: &mut Self::Scratch,
        program: &DirectProgram,
        extract: ExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        options: ExecutionOptions<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE provider session,
    /// streaming bounded deduplicated mid-walk hit chunks directly into `hit_sink` and returning
    /// remaining tail / buffered findings on `FileExecutionOutcome::hits`.
    ///
    /// # Errors
    /// Propagates encoding, parser, evaluator, or sink failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_and_extract_streaming<H>(
        &self,
        scratch: &mut Self::Scratch,
        request: StreamExecutionRequest<'_>,
        hit_sink: &mut H,
    ) -> Result<FileExecutionOutcome, WalkError>
    where
        H: DirectHitSink;
}
