//! Direct-pull execution contract for `direct_match`.

use super::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome,
};
use super::types::{
    DirectExtractPlan, DirectMatchStreamBind, ProfiledStreamExecutionRequest,
    StreamExecutionRequest,
};
use crate::compare::schema::{ExtractProgram, ExtractedRowList};
use crate::direct_walk::schema::WalkAction;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;

/// Zero-copy streaming sink receiving bounded deduplicated `DirectHit` chunks during evaluation.
pub trait DirectHitSinkServicePort {
    /// Consume one non-empty deduplicated chunk of finalized `DirectHit`s.
    ///
    /// # Errors
    /// Propagates sink or walk errors to abort execution immediately.
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError>;
}

/// Streaming execution session bound to one `DirectMatchServicePort` and one `DirectHitSinkServicePort`.
pub trait DirectMatchStreamServicePort {
    /// Execute ordinary matching and optional Stage-1 extraction in ONE screened provider session,
    /// streaming bounded deduplicated mid-walk hit chunks into the bound hit sink.
    ///
    /// # Errors
    /// Propagates encoding, parser, evaluator, or sink failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_and_extract_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE diagnosed provider session
    /// (opening the syntax tree unconditionally for diagnostics) while streaming hit chunks.
    ///
    /// # Errors
    /// Propagates encoding, parser, evaluator, or sink failures.
    fn execute_and_extract_diagnosed_streaming(
        &mut self,
        request: StreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE screened profiled provider
    /// session, streaming hit chunks and accumulating counters into `request.profile`.
    ///
    /// # Errors
    /// Propagates encoding, parser, evaluator, or sink failures.
    fn execute_and_extract_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE diagnosed profiled provider
    /// session, streaming hit chunks and accumulating counters into `request.profile`.
    ///
    /// # Errors
    /// Propagates encoding, parser, evaluator, or sink failures.
    fn execute_and_extract_diagnosed_profiled_streaming(
        &mut self,
        request: ProfiledStreamExecutionRequest<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;
}

/// Per-worker direct-pull executor owning reusable provider and walk-runner scratch buffers.
pub trait DirectMatchServicePort {
    /// Per-call streaming session binding `&'a mut Self` with a caller-supplied `DirectHitSinkServicePort`.
    type StreamSession<'a, H: DirectHitSinkServicePort + 'a>: DirectMatchStreamServicePort
        + From<DirectMatchStreamBind<'a, Self, H>>
    where
        Self: 'a + Sized;

    /// Gate an entire directory subtree before reading any files inside it.
    ///
    /// # Errors
    /// Propagates evaluation refusal.
    fn enter_directory(
        &self,
        program: &DirectProgram,
        directory: NameText<'_>,
    ) -> Result<WalkAction, WalkError>;

    /// Execute `program` against one file with pre-parse screening enabled (skips parsing when gates reject).
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance` along with syntax-independent hits and diagnostics.
    fn execute(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute `program` against one file in diagnosed mode (always opens the syntax tree to collect diagnostics).
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_diagnosed(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute `program` against one file and accumulate pure RyoQL execution counters into `profile`.
    ///
    /// # Errors
    /// Propagates encoding, parser, tree, or evaluator failures; syntax rejection is preserved
    /// honestly on `FileExecutionOutcome::acceptance`.
    fn execute_profiled(
        &mut self,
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
        &mut self,
        program: &ExtractProgram,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        out: &mut ExtractedRowList,
    ) -> Result<(), WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE screened provider session.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures; syntax rejection is preserved honestly
    /// on `FileExecutionOutcome::acceptance` without clearing findings or diagnostics.
    fn execute_and_extract(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE diagnosed provider session.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures.
    fn execute_and_extract_diagnosed(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE screened profiled provider session.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures.
    fn execute_and_extract_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError>;

    /// Execute ordinary matching and optional Stage-1 extraction in ONE diagnosed profiled provider session.
    ///
    /// # Errors
    /// Propagates encoding, parser, or evaluator failures.
    fn execute_and_extract_diagnosed_profiled(
        &mut self,
        program: &DirectProgram,
        extract: DirectExtractPlan<'_>,
        file: FileContext<'_>,
        source: ByteSlice<'_>,
        profile: &mut ExecutionProfile,
    ) -> Result<FileExecutionOutcome, WalkError>;
}
