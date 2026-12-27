//! Service port for evaluating token-root clauses on a visited AST node.

use crate::direct_match::concepts::screener::types::{ActiveScreenView, TokenRootPlan};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken, TokenSelection};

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

/// One admitted token-root candidate emitted for matcher evaluation.
#[derive(Clone, Copy, Debug)]
pub struct TokenRootHit<Node> {
    /// Admitted token-root clause identifier.
    pub cid: ClauseId,
    /// Owning AST ancestor frame.
    pub owner: AncestorFrame<Node>,
    /// Matching lexical token.
    pub token: SyntaxToken,
    /// Zero-based unfiltered token ordinal on `owner`.
    pub field_index: Count,
}

/// Borrowed inputs for evaluating context-free flat token-root clauses across a file.
#[derive(Debug)]
pub struct FlatTokenInput<'a, Node> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Full UTF-8 source bytes for the file.
    pub source: SourceBytes<'a>,
    /// Per-file lazily populated physical line-start byte offsets for exact-line token dispatch.
    pub line_starts: &'a mut Vec<Count>,
    /// Token selection mask for the flat file token stream.
    pub selection: TokenSelection,
    /// Root AST owner frame attached to flat token hits.
    pub root_owner: AncestorFrame<Node>,
}

/// Per-file token-root session borrowing one service and one live syntax tree.
pub trait TokenRootsSessionServicePort<Node> {
    /// Scan tokens owned by `input.node` and append fast-gate-admitted hits to `out`.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TokenRootInput<'_, Node>,
        out: &mut Vec<TokenRootHit<Node>>,
    ) -> Result<(), WalkError>;

    /// Scan all file-wide lexical tokens for context-free flat token-root clauses in one flat pass.
    ///
    /// # Errors
    /// Propagates invalid token byte spans.
    fn eval_flat(
        &mut self,
        active: ActiveScreenView<'_>,
        input: FlatTokenInput<'_, Node>,
        out: &mut Vec<TokenRootHit<Node>>,
    ) -> Result<(), WalkError>;
}

/// Pre-scans, loads, and fast-gates lexical tokens owned by an AST node for token-root clauses.
pub trait TokenRootsServicePort {
    /// Per-file session borrowing `&'a mut Self` and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: TokenRootsSessionServicePort<T::Node>
        + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;

    /// Clear and cap per-file scratch buffers before evaluating a new file.
    fn reset_file(&mut self);
}
