//! Service port for evaluating token-root clauses on a visited AST node or flat lexical stream.

use crate::direct_match::concepts::screener::types::{ActiveScreenView, TokenRootPlan};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::DirectProgram;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, SyntaxToken, SyntaxTokenList, TokenSelection,
};
use ryo_language::{Count, Flag};

/// Inclusive start offset into `RootScanScratch::live_chunks`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ChunkPoolStart(pub(super) u32);

/// Number of live regex chunk entries belonging to one token kind bucket.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ChunkPoolLen(pub(super) u16);

/// Dense token kind table index (`0..KIND_LIMIT`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TokenKindSlot(pub(super) usize);

/// Flat range inside `RootScanScratch::live_chunks` for one token kind bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FlatChunkRange {
    /// Raised once this kind's live chunks were populated for the current file.
    pub(super) scanned: Flag,
    /// Inclusive start index inside `live_chunks`.
    pub(super) start: ChunkPoolStart,
    /// Number of live chunk indices belonging to this kind.
    pub(super) len: ChunkPoolLen,
}

/// Active wildcard chunk-cache mode populated inside `RootScanScratch::live_any_chunks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChunkCacheMode {
    /// `live_any_chunks` has not yet been primed for the current file.
    Unprimed,
    /// `live_any_chunks` holds live chunk indices for `node_any_token_dispatch`.
    Node,
    /// `live_any_chunks` holds live chunk indices for `flat_any_token_dispatch`.
    Flat,
}

/// Reusable per-worker scratch buffers owned outside stateless [`TokenRootsServicePort`].
#[derive(Debug)]
pub struct RootScanScratch {
    /// Reusable buffer for per-node or per-file syntax tokens.
    pub(super) scratch_tokens: SyntaxTokenList,
    /// Reusable flat pool of live regex chunk indices shared across `eval_node` and `eval_flat`.
    pub(super) live_chunks: Vec<Count>,
    /// Reusable per-token-kind lazy range table into `live_chunks`.
    pub(super) kind_range: Vec<FlatChunkRange>,
    /// Reusable dirty list of token kinds populated in `kind_range`.
    pub(super) touched_kinds: Vec<TokenKindSlot>,
    /// Reusable live regex chunk indices for wildcard token dispatch (`node_any` / `flat_any`).
    pub(super) live_any_chunks: Vec<Count>,
    /// Which wildcard bucket (`Node` or `Flat`), if any, is currently cached in `live_any_chunks`.
    pub(super) chunk_cache_mode: ChunkCacheMode,
}

/// Borrowed inputs for evaluating active token-root clauses on one visited AST node.
#[derive(Debug)]
pub struct RootScanInput<'a, Node> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Full UTF-8 source bytes for the file.
    pub source: SourceBytes<'a>,
    /// Per-file lazily populated physical line-start byte offsets for exact-line token dispatch.
    pub line_starts: &'a mut Vec<Count>,
    /// Per-file token-root scan plan.
    pub token_plan: TokenRootPlan,
    /// Visited owning AST node.
    pub node: Node,
    /// Facts of the visited owning AST node.
    pub facts: NodeFacts,
    /// Proper AST ancestor frames enclosing `node` (excludes `node` itself).
    pub ancestors: &'a [AncestorFrame<Node>],
}

/// One admitted lifetime-free token-root candidate emitted for matcher evaluation.
#[derive(Clone, Copy, Debug)]
pub struct RootScanHit {
    /// Admitted token-root clause identifier.
    pub cid: ClauseId,
    /// Matching lexical token.
    pub token: SyntaxToken,
    /// Zero-based unfiltered token ordinal on the owning AST node (or `0` for flat tokens).
    pub field_index: Count,
}

/// Ordered list of admitted token-root candidates populated by `TokenRootsSessionServicePort`.
#[derive(Clone, Debug)]
pub struct RootScanHitList(pub Vec<RootScanHit>);

/// Borrowed inputs for evaluating context-free flat token-root clauses across a file.
#[derive(Debug)]
pub struct FlatTokenInput<'a> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Full UTF-8 source bytes for the file.
    pub source: SourceBytes<'a>,
    /// Per-file lazily populated physical line-start byte offsets for exact-line token dispatch.
    pub line_starts: &'a mut Vec<Count>,
    /// Token selection mask for the flat file token stream.
    pub selection: TokenSelection,
}

/// Per-file token-root session borrowing one stateless service, worker scratch, and one live syntax tree.
pub trait TokenRootsSessionServicePort<Node> {
    /// Scan tokens owned by `input.node` and append fast-gate-admitted hits to `out`.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: RootScanInput<'_, Node>,
        out: &mut RootScanHitList,
    ) -> Result<(), WalkError>;

    /// Scan all file-wide lexical tokens for context-free flat token-root clauses in one flat pass.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut RootScanHitList,
    ) -> Result<(), WalkError>;
}

/// Selector identifying which line fused bucket to dispatch against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineBucketSlot {
    /// Current-line `line_dispatch` bucket.
    Current,
    /// Previous-line `line_prev_dispatch` bucket.
    Prev,
    /// Next-line `line_next_dispatch` bucket.
    Next,
}

/// Optional 1-based line number supplied to [`TokenRootsServicePort::collect_line_bucket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineQueryNumber {
    /// Exact line number is omitted.
    None,
    /// One-based line index of the candidate source line.
    OneBased(Count),
}

/// Borrowed inputs for collecting candidate clause IDs from one line `FusedBucket`.
#[derive(Clone, Copy, Debug)]
pub struct LineBucketQuery<'a> {
    /// Compiled pack program owning the line dispatch buckets.
    pub program: &'a DirectProgram,
    /// Selector choosing `line_dispatch`, `line_prev_dispatch`, or `line_next_dispatch`.
    pub slot: LineBucketSlot,
    /// Pre-filtered live regex chunk indices for the selected bucket.
    pub live_chunks: &'a [Count],
    /// Candidate line bytes.
    pub bytes: SourceBytes<'a>,
    /// One-based line number for `exact_line` lookup.
    pub line_number: LineQueryNumber,
}

/// Owned buffer of candidate clause IDs populated by [`TokenRootsServicePort::collect_line_bucket`].
#[derive(Debug)]
pub struct ClauseIdList(pub Vec<ClauseId>);

/// Per-file lexical token-root session borrowing one stateless service, worker scratch, and lexical file.
pub trait TokenRootsLexicalSessionServicePort {
    /// Scan all file-wide lexical tokens on a rejected lexical file for flat token-root clauses.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut RootScanHitList,
    ) -> Result<(), WalkError>;
}

/// Stateless pre-scanner and fast-gater for lexical tokens owned by an AST node or lexical file.
pub trait TokenRootsServicePort {
    /// Per-file session borrowing `&'a Self`, `&'a mut RootScanScratch`, and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: TokenRootsSessionServicePort<T::Node>
        + From<(&'a Self, &'a mut RootScanScratch, &'a T)>
    where
        Self: 'a;

    /// Per-file lexical session borrowing `&'a Self`, `&'a mut RootScanScratch`, and `&'a L`.
    type LexicalSession<'a, L: LexicalFileServicePort + 'a>: TokenRootsLexicalSessionServicePort
        + From<(&'a Self, &'a mut RootScanScratch, &'a L)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker token-root scratch buffers.
    fn new_scratch(&self) -> RootScanScratch;

    /// Clear and cap per-file scratch buffers in `scratch` before evaluating a new file.
    fn reset_file(&self, scratch: &mut RootScanScratch);

    /// Append every clause ID in `query.bucket` matching `query.bytes` and `query.line_query` to `out`.
    ///
    /// # Errors
    /// Propagates internal bucket dispatch failures.
    fn collect_line_bucket(
        &self,
        query: LineBucketQuery<'_>,
        out: &mut ClauseIdList,
    ) -> Result<(), WalkError>;
}
