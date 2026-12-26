//! Passive per-file run input and observation/diagnostic target enums for `walk_runner`.

use crate::direct_match::schema::{DirectHit, DirectProgram, ExecutionProfile, FileContext, SourceBytes};
use ryo_language::ByteSpan;

/// Static selection between quiet hot-path execution and granular profiling.
#[derive(Debug)]
pub enum WalkProfile<'a> {
    /// Unobserved hot path (zero profiling writes or timestamps).
    Quiet,
    /// Granular profiling accumulator owned by caller.
    Profiled(&'a mut ExecutionProfile),
}

/// Static selection between discarding or collecting parser and semantic diagnostics.
#[derive(Debug)]
pub enum DiagnosticTarget<'a> {
    /// Discard diagnostics on the hot path.
    Ignore,
    /// Append syntax and semantic diagnostic spans into caller buffer.
    Collect(&'a mut Vec<ByteSpan>),
}

/// Per-file execution inputs borrowed for one `open_tree` call.
#[derive(Debug)]
pub struct WalkRunInput<'a> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Relative path of the file being walked.
    pub file: FileContext<'a>,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Output buffer receiving final deduplicated hits.
    pub results: &'a mut Vec<DirectHit>,
    /// Optional granular profiling accumulator.
    pub profile: WalkProfile<'a>,
    /// Optional parser/semantic diagnostic collector.
    pub diagnostics: DiagnosticTarget<'a>,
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

/// Which trie table is active during the current preorder pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkPhase {
    /// Phase-1 emission pass.
    Emit,
    /// Phase-2 exclusion pass.
    Exclude,
}
