//! Passive per-file run input, reusable worker scratch, and target enums for `walk_runner`.

use super::concepts::walk_pass::types::WalkPassScratch;
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagScratch;
use crate::direct_match::concepts::matched_hits::schema::HitHeader;
use crate::direct_match::concepts::matcher::types::MatcherScratch;
use crate::direct_match::concepts::program_ir::schema::SlotAncCount;
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, WalkObserver};
use ryo_language::Flag;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::DiagnosticSpanList;

/// Reusable per-worker scratch buffers owned outside stateless [`super::interface::WalkRunnerServicePort`].
#[derive(Debug)]
pub struct WalkRunnerScratch {
    /// Reusable walk-pass screening, token-root, and line scratch buffers.
    pub(super) pass: WalkPassScratch,
    /// Reusable structural VM matcher scratch buffers.
    pub(super) matcher: MatcherScratch,
    /// Reusable trie-dispatch deduplication scratch buffers.
    pub(super) trie: DecisionDagScratch,
    /// Recycled `MatchedHits::headers` buffer persisted across files on this worker.
    pub(super) hit_headers: Vec<HitHeader>,
    /// Recycled `MatchedHits::anc_counts` buffer persisted across files on this worker.
    pub(super) hit_anc_counts: Vec<SlotAncCount>,
}

/// Static selection for ordinary Stage-1 matching during one provider session.
#[derive(Debug)]
pub enum WalkMatchTarget<'a> {
    /// No ordinary Stage-1 matching requested (extraction-only session).
    None,
    /// Execute `program`, writing remaining tail / buffered findings into `results`.
    Collect {
        /// Compiled ordinary match program.
        program: &'a DirectProgram,
        /// Output buffer receiving remaining tail / buffered deduplicated hits.
        results: &'a mut Vec<DirectHit>,
    },
}

/// Static selection for Stage-1 summary row extraction during the same provider session.
#[derive(Debug)]
pub enum ExtractTarget<'a> {
    /// Standard single-file `DirectHit` emission only (zero extraction cost).
    None,
    /// Project surviving Stage-1 matches of `program` into typed `ExtractedRow`s on the same live tree.
    Collect {
        /// Compiled Stage-1 extraction program.
        program: &'a ExtractProgram,
        /// Output buffer receiving extracted rows.
        rows: &'a mut Vec<ExtractedRow>,
    },
}

/// Per-file execution inputs borrowed for one canonical `open_tree` session.
#[derive(Debug)]
pub struct WalkRunInput<'a, 'p, F> {
    /// Ordinary matching target (if active for this file).
    pub match_target: WalkMatchTarget<'a>,
    /// Stage-1 extraction target (if active for this file).
    pub extract: ExtractTarget<'a>,
    /// Relative path and metadata of the file being walked.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: ByteSlice<'a>,
    /// Execution observer (`Quiet` or `Profiled`).
    pub observer: &'a mut WalkObserver<'p>,
    /// Streaming callback receiving bounded mid-walk finalized `DirectHit` chunks.
    pub on_hits: &'a mut F,
    /// Parser and semantic diagnostic collector (always preserved, never discarded).
    pub diagnostics: &'a mut DiagnosticSpanList,
    /// Raised immediately when an AST `TreeConsumerServicePort::Walk` executes on this session.
    pub ast_walk_ran: &'a mut Flag,
}

/// Which clause families should run on an active visited node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveDispatch {
    /// Neither node nor token-root clauses match; visit only for profiling counters.
    ProfileOnly,
    /// Node-root clauses only.
    NodeOnly,
    /// Token-root clauses only.
    TokenOnly,
    /// Both node-root and token-root clauses.
    Both,
}

/// Which canonical pass mode is active during the current walk pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkPhase {
    /// Phase-1 canonical emission pass (AST, binding roots, tokens, file, and line clauses).
    Emit,
    /// Phase-2 exclusion pass.
    Exclude,
}
