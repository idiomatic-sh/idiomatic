//! Passive per-file run input, reusable worker scratch, and target enums for `walk_runner`.

use super::concepts::walk_pass::types::WalkPassScratch;
use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_match::concepts::matcher::types::MatcherScratch;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchScratch;
use crate::direct_match::schema::hit_slab::HitHeader;
use crate::direct_match::schema::internal::SlotAncCount;
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, SourceBytes};
use ryo_language::ByteSpan;

/// Reusable per-worker scratch buffers owned outside stateless [`super::interface::WalkRunnerServicePort`].
pub struct WalkRunnerScratch {
    /// Reusable walk-pass screening, token-root, and line scratch buffers.
    pub(super) pass: WalkPassScratch,
    /// Reusable structural VM matcher scratch buffers.
    pub(super) matcher: MatcherScratch,
    /// Reusable trie-dispatch deduplication scratch buffers.
    pub(super) trie: TrieDispatchScratch,
    /// Recycled `HitSlab::headers` buffer persisted across files on this worker.
    pub(super) hit_headers: Vec<HitHeader>,
    /// Recycled `HitSlab::anc_counts` buffer persisted across files on this worker.
    pub(super) hit_anc_counts: Vec<SlotAncCount>,
}

impl std::fmt::Debug for WalkRunnerScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WalkRunnerScratch").finish_non_exhaustive()
    }
}

impl WalkRunnerScratch {
    /// Construct a fresh worker scratch bundle from concept-level scratch allocations.
    #[must_use]
    pub const fn new(
        pass: WalkPassScratch,
        matcher: MatcherScratch,
        trie: TrieDispatchScratch,
    ) -> Self {
        Self {
            pass,
            matcher,
            trie,
            hit_headers: Vec::new(),
            hit_anc_counts: Vec::new(),
        }
    }
}

/// Static selection for ordinary Stage-1 matching during one provider session.
#[derive(Debug)]
pub enum MatchTarget<'a, H> {
    /// No ordinary Stage-1 matching requested (extraction-only session).
    None,
    /// Execute `program`, streaming bounded finalized hit chunks into `stream_sink` and writing
    /// remaining tail / buffered findings into `results`.
    Collect {
        /// Compiled ordinary match program.
        program: &'a DirectProgram,
        /// Output buffer receiving remaining tail / buffered deduplicated hits.
        results: &'a mut Vec<DirectHit>,
        /// Streaming sink receiving bounded mid-walk finalized `DirectHit` chunks.
        stream_sink: &'a mut H,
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
pub struct WalkRunInput<'a, O, H> {
    /// Ordinary matching target (if active for this file).
    pub match_target: MatchTarget<'a, H>,
    /// Stage-1 extraction target (if active for this file).
    pub extract: ExtractTarget<'a>,
    /// Relative path and metadata of the file being walked.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Zero-cost monomorphized execution observer (`QuietObserver` or `ProfiledObserver`).
    pub observer: &'a mut O,
    /// Parser and semantic diagnostic collector (always preserved, never discarded).
    pub diagnostics: &'a mut Vec<ByteSpan>,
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
