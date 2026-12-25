//! Contract for the stateless zero-alloc flat register VM structural matcher.

use super::types::{NodeStep, RootTokenCache};
use crate::direct_match::schema::{ClauseId, CompiledClause, StructuralHit};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};

/// Per-file bound matcher session borrowing one live `SyntaxTreeServicePort`.
pub trait MatcherSessionServicePort<Node> {
    /// Reset per-node root token cache state before dispatching clauses on one visited AST node.
    fn begin_node(&mut self, node: Node, cache_root_tokens: RootTokenCache);

    /// Match a root AST node against `clause.vm` and append surviving hits directly to `hits`.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_root(
        &mut self,
        step: &mut NodeStep<'_, Node>,
        cid: ClauseId,
        node: Node,
        facts: NodeFacts,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<Node>>,
    ) -> Result<(), WalkError>;

    /// Match a `Token` or `Element` root shape against one direct lexical token of `owner`.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_token_root(
        &mut self,
        step: &mut NodeStep<'_, Node>,
        cid: ClauseId,
        owner: AncestorFrame<Node>,
        token: SyntaxToken,
        field_index: Count,
        clause: &CompiledClause,
        hits: &mut Vec<StructuralHit<Node>>,
    ) -> Result<(), WalkError>;
}

/// Bind a per-file structural matcher session over any live `SyntaxTreeServicePort`.
pub trait MatcherServicePort: Send + Sync {
    /// Per-file session handle borrowing `&'a T` and reusing worker scratch.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: MatcherSessionServicePort<T::Node>
    where
        Self: 'a;

    /// Open a per-file structural matcher session over one live `SyntaxTreeServicePort`.
    fn open<'a, T: SyntaxTreeServicePort + 'a>(&'a self, tree: &'a T) -> Self::Session<'a, T>;
}
