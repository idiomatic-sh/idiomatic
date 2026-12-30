//! Request and extraction-plan value types composing `direct_match` and `compare` schemas.

use super::schema::{DirectProgram, ExecutionProfile, FileContext};
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::walk_runner::types::WalkRunnerScratch;
use ryo_language::author::types::ByteSlice;

/// Optional Stage-1 extraction program paired with ordinary matching inside one provider session.
#[derive(Debug)]
pub enum DirectExtractPlan<'a> {
    /// Ordinary matching only.
    None,
    /// Also extract Stage-1 summary rows during the same provider session, appending into `rows`.
    Extract {
        /// Compiled Stage-1 extraction program.
        program: &'a ExtractProgram,
        /// Caller-owned output buffer receiving extracted summary rows.
        rows: &'a mut Vec<ExtractedRow>,
    },
}

/// Bundled per-file inputs for quiet streaming `DirectMatchStreamServicePort::execute_and_extract_streaming`.
#[derive(Debug)]
pub struct StreamExecutionRequest<'a> {
    /// Compiled ordinary match program.
    pub program: &'a DirectProgram,
    /// Optional Stage-1 extraction program and output row buffer.
    pub extract: DirectExtractPlan<'a>,
    /// File path and host metadata.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: ByteSlice<'a>,
}

/// Bundled per-file inputs for profiled streaming execution with a live `ExecutionProfile`.
#[derive(Debug)]
pub struct ProfiledStreamExecutionRequest<'a> {
    /// Compiled ordinary match program.
    pub program: &'a DirectProgram,
    /// Optional Stage-1 extraction program and output row buffer.
    pub extract: DirectExtractPlan<'a>,
    /// File path and host metadata.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: ByteSlice<'a>,
    /// Caller-owned live execution profile accumulating pure RyoQL execution counters.
    pub profile: &'a mut ExecutionProfile,
}

/// Session binding pairing a per-worker `DirectMatchServicePort` with a streaming hit sink.
#[derive(Debug)]
pub struct DirectMatchStreamBind<'a, S, H> {
    /// Mutable borrow of the per-worker direct-match service.
    pub service: &'a mut S,
    /// Mutable borrow of the caller-supplied streaming hit sink.
    pub sink: &'a mut H,
}

/// Reusable per-worker scratch storage owned inside `DirectMatchService`.
#[derive(Debug)]
pub(super) struct DirectMatchScratch<S> {
    /// Reusable provider-local parser storage (e.g., AST arena).
    pub(super) storage: S,
    /// Reusable walk-runner scratch buffers.
    pub(super) runner: WalkRunnerScratch,
}
