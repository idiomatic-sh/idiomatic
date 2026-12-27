//! Service port for evaluating token-root clauses on a visited AST node or flat lexical stream.

use crate::direct_match::concepts::screener::types::{ActiveScreenView, TokenRootPlan};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken, TokenSelection};

/// Flat range inside `FlatChunkScratch::live_chunks` for one token kind bucket.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct FlatChunkRange {
    /// Raised once this kind's live chunks were populated for the current file.
    pub(super) scanned: ryo_language::Flag,
    /// Inclusive start index inside `live_chunks`.
    pub(super) start: u32,
    /// Number of live chunk indices belonging to this kind.
    pub(super) len: u16,
}

impl FlatChunkRange {
    /// Construct an unscanned empty chunk range.
    pub(super) const fn unscanned() -> Self {
        Self {
            scanned: ryo_language::Flag::Lowered,
            start: 0,
            len: 0,
        }
    }
}

/// Reusable per-worker scratch buffers owned outside stateless [`TokenRootsServicePort`].
pub struct TokenRootsScratch {
    /// Reusable buffer for per-node or per-file syntax tokens.
    pub(super) scratch_tokens: Vec<SyntaxToken>,
    /// Reusable flat pool of live regex chunk indices for `eval_flat`.
    pub(super) live_chunks: Vec<usize>,
    /// Reusable per-token-kind lazy range table into `live_chunks`.
    pub(super) kind_range: Vec<FlatChunkRange>,
    /// Reusable dirty list of token kinds populated in `kind_range`.
    pub(super) touched_kinds: Vec<usize>,
    /// Reusable live regex chunk indices for `flat_any_token_dispatch`.
    pub(super) live_any_chunks: Vec<usize>,
}

impl std::fmt::Debug for TokenRootsScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenRootsScratch").finish_non_exhaustive()
    }
}

impl TokenRootsScratch {
    /// Allocate fresh empty token-root scratch buffers.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            scratch_tokens: Vec::new(),
            live_chunks: Vec::new(),
            kind_range: Vec::new(),
            touched_kinds: Vec::new(),
            live_any_chunks: Vec::new(),
        }
    }
}

/// Borrowed inputs for evaluating active token-root clauses on one visited AST node.
#[derive(Debug)]
pub struct TokenRootInput<'a, Node> {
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
    /// Source slice covering `facts.span`.
    pub nbytes: SourceBytes<'a>,
}

/// One admitted lifetime-free token-root candidate emitted for matcher evaluation.
#[derive(Clone, Copy, Debug)]
pub struct TokenRootHit {
    /// Admitted token-root clause identifier.
    pub cid: ClauseId,
    /// Matching lexical token.
    pub token: SyntaxToken,
    /// Zero-based unfiltered token ordinal on the owning AST node (or `0` for flat tokens).
    pub field_index: Count,
}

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
        input: TokenRootInput<'_, Node>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError>;

    /// Scan all file-wide lexical tokens for context-free flat token-root clauses in one flat pass.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError>;
}

/// Stateless pre-scanner and fast-gater for lexical tokens owned by an AST node or lexical file.
pub trait TokenRootsServicePort {
    /// Per-file session borrowing `&'a Self`, `&'a mut TokenRootsScratch`, and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: TokenRootsSessionServicePort<T::Node>
        + From<(&'a Self, &'a mut TokenRootsScratch, &'a T)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker token-root scratch buffers.
    fn new_scratch(&self) -> TokenRootsScratch;

    /// Clear and cap per-file scratch buffers in `scratch` before evaluating a new file.
    fn reset_file(&self, scratch: &mut TokenRootsScratch);

    /// Scan all file-wide lexical tokens on a rejected `LexicalFileServicePort` for flat token-root clauses.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_flat_lexical<L>(
        &self,
        scratch: &mut TokenRootsScratch,
        lexical: &L,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_>,
        out: &mut Vec<TokenRootHit>,
    ) -> Result<(), WalkError>
    where
        L: LexicalFileServicePort;
}
