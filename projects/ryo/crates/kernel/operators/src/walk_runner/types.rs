//! Passive per-file run input and observation/diagnostic target enums for `walk_runner`.

use crate::compare::schema::{ExtractProgram, ExtractedRow};
use crate::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, SourceBytes,
};
use ryo_language::ByteSpan;

/// Static selection between quiet hot-path execution and granular profiling.
#[derive(Debug)]
pub enum WalkProfile<'a> {
    /// Unobserved hot path (zero profiling writes or timestamps).
    Quiet,
    /// Granular profiling accumulator owned by caller.
    Profiled(&'a mut ExecutionProfile),
}

/// Static selection for ordinary Stage-1 matching during one provider session.
#[derive(Debug)]
pub enum MatchTarget<'a> {
    /// No ordinary Stage-1 matching requested (extraction-only session).
    None,
    /// Execute `program` and write surviving findings into `results`.
    Collect {
        /// Compiled ordinary match program.
        program: &'a DirectProgram,
        /// Output buffer receiving final deduplicated tree-pass hits.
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
pub struct WalkRunInput<'a> {
    /// Ordinary matching target (if active for this file).
    pub match_target: MatchTarget<'a>,
    /// Stage-1 extraction target (if active for this file).
    pub extract: ExtractTarget<'a>,
    /// Relative path and metadata of the file being walked.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Granular profiling accumulator (shared across matching and extraction).
    pub profile: WalkProfile<'a>,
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
    /// Phase-1 canonical emission pass (AST, tokens, file, and line clauses).
    Emit,
    /// Phase-2 exclusion pass.
    Exclude,
}
