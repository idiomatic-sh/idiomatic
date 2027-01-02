//! Passive internal data types and transparent domain newtypes for `token_roots`.

use super::interface::{RootScanHit, RootScanScratch};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_fused::schema::{
    LineNumberQuery, LiveChunkList, OwnerKindQuery,
};
use crate::direct_match::concepts::vm_ir::schema::{BitWord, ClauseId, SourceBytes};
use crate::direct_match::schema::DirectProgram;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken};
use ryo_language::{Count, Flag, KindBits};

/// Transparent two-word `[u64; 2]` 128-bit ASCII byte bitmask for token fast gates.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TokenAsciiMask(pub(super) [u64; 2]);

/// Transparent single byte needle checked against a `TokenAsciiMask`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TokenByteNeedle(pub(super) u8);

/// Borrowed admission view used for bounded fused-chunk liveness checks (`<= 16` clauses/chunk).
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(super) struct AdmittedClauses<'a>(pub(super) &'a [BitWord]);

/// Closed outcome of evaluating one candidate token-root clause against its fast gate.
#[derive(Clone, Copy)]
pub(super) enum AdmittedTokenHit {
    /// Candidate clause was rejected by admission, owner-context, or fast-gate checks.
    Skip,
    /// Candidate clause passed and produced a token-root hit.
    Hit(RootScanHit),
}

/// Borrowed context for evaluating one AST-owned candidate token inside `eval_node`.
pub(super) struct NodeTokenEvalCtx<'a> {
    /// Active screen view for the current file.
    pub(super) active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    pub(super) program: &'a DirectProgram,
    /// Full file source bytes.
    pub(super) source: SourceBytes<'a>,
    /// Owning AST node kind.
    pub(super) owner_kind: KindBits,
    /// Precomputed bitmask of proper AST ancestor kinds enclosing the owning node.
    pub(super) proper_anc_mask: KindMask,
    /// Raised when an earlier token on the owning node had the same kind as `tok`.
    pub(super) has_prior_same_kind: Flag,
    /// Zero-based index of `tok` within the owning node's token list.
    pub(super) token_index: Count,
    /// Token currently under evaluation.
    pub(super) tok: SyntaxToken,
    /// Raw bytes of `tok`.
    pub(super) tbytes: SourceBytes<'a>,
}

/// Context shared when evaluating flat-scope token buckets for a single token.
pub(super) struct FlatEvalCtx<'a> {
    /// Active screen view for the current file.
    pub(super) active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    pub(super) program: &'a DirectProgram,
    /// Full source bytes of the file.
    pub(super) source: SourceBytes<'a>,
    /// Current token under evaluation.
    pub(super) tok: SyntaxToken,
    /// Token source byte slice.
    pub(super) tbytes: SourceBytes<'a>,
}

/// Co-mutated evaluator state for dispatching a file's flat token stream.
pub(super) struct FlatTokenRunner<'a> {
    /// Active screen view for the current file.
    pub(super) active: ActiveScreenView<'a>,
    /// Compiled direct-match program.
    pub(super) program: &'a DirectProgram,
    /// Full source bytes of the file.
    pub(super) source: SourceBytes<'a>,
    /// Lazily populated physical line-start byte offsets.
    pub(super) line_starts: &'a mut Vec<Count>,
    /// Reusable flat live-chunk scratch.
    pub(super) scratch: &'a mut RootScanScratch,
    /// Destination hit buffer.
    pub(super) out: &'a mut Vec<RootScanHit>,
}

/// Closed dispatch target selecting AST-owned or flat-scope clause evaluation without closures.
#[derive(Clone, Copy)]
pub(super) enum BucketEvalTarget<'a> {
    /// Evaluate candidate clauses against one AST-owned token context.
    Node(&'a NodeTokenEvalCtx<'a>),
    /// Evaluate candidate clauses against one flat-scope token context.
    Flat(&'a FlatEvalCtx<'a>),
}

/// Per-token query parameters for dispatching one `FusedBucket`.
#[derive(Clone, Copy)]
pub(super) struct BucketQuery<'a> {
    /// Pre-filtered live regex chunk indices.
    pub(super) live_chunks: LiveChunkList<'a>,
    /// Optional 1-based line number for `exact_line` lookup.
    pub(super) line_num: LineNumberQuery,
    /// Optional owning AST kind for `owner_kind` lookup.
    pub(super) owner_kind: OwnerKindQuery,
}

/// Pre-scanned byte classification flags for fused `RegexSet` chunks in `token_roots`.
#[derive(Clone, Copy, Debug)]
pub(super) struct TokenSliceClasses {
    /// Raised when the slice contains at least one ASCII non-whitespace byte.
    pub(super) has_ascii_non_ws: Flag,
    /// Raised when the slice contains an ASCII or UTF-8 digit lead byte.
    pub(super) has_digit: Flag,
}

/// Co-mutated hit sink dispatching matched `FusedBucket` clause IDs into either token hits or line candidates.
pub(super) enum BucketHitSink<'a, 'b> {
    /// Evaluate candidate clauses against one AST-owned or flat-scope token context and emit hits.
    Token {
        /// Active AST-owned or flat-scope evaluation context.
        target: BucketEvalTarget<'a>,
        /// Output buffer receiving admitted hits.
        out: &'b mut Vec<RootScanHit>,
    },
    /// Append matching line-bucket clause IDs directly without token fast-gate evaluation.
    Line {
        /// Borrowed candidate line bytes.
        bytes: SourceBytes<'a>,
        /// Output buffer receiving matching clause IDs.
        out: &'b mut Vec<ClauseId>,
    },
}
