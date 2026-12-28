//! Contract for the zero-alloc flat register VM structural matcher.

use super::types::{MatchTarget, MatcherScratch, RootTokenCache, TokenRootAnchor};
use crate::direct_match::concepts::trie_dispatch::interface::DagResumeHit;
use crate::direct_match::schema::{ClauseId, CompiledClause, DirectProgram, MatcherObserver};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

/// Per-file bound matcher session borrowing one live `SyntaxTreeServicePort` and owning reusable VM state.
pub trait MatcherSessionServicePort<Node, O: MatcherObserver> {
    /// Reset per-program caches when switching `DirectProgram` on the same syntax tree
    /// while retaining warm per-tree structural caches and scratch capacities.
    fn reset_for_program(&mut self);

    /// Reset per-node root token cache state before dispatching clauses on one visited AST node.
    fn begin_node(&mut self, node: Node, cache_root_tokens: RootTokenCache);

    /// Match a root AST node against `clause.vm` and append surviving hits directly to `target.hits`.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_root(
        &mut self,
        target: &mut MatchTarget<'_, '_, Node>,
        cid: ClauseId,
        node: Node,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError>;

    /// Resume matching a root AST node at a DAG-proven `resume_pc` using pre-seeded prefix nodes.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_root_resume(
        &mut self,
        target: &mut MatchTarget<'_, '_, Node>,
        program: &DirectProgram,
        resume: &DagResumeHit<Node>,
        root: Node,
        root_facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError>;

    /// Match a `Token` or `Element` root shape against one direct lexical token of `anchor.owner`.
    ///
    /// # Errors
    /// Propagates tree or span invariant failures.
    fn match_token_root(
        &mut self,
        target: &mut MatchTarget<'_, '_, Node>,
        cid: ClauseId,
        anchor: TokenRootAnchor<Node>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError>;

    /// Take accumulated per-session matcher observer timings, resetting the session observer to empty.
    fn take_observer(&mut self) -> O;
}

/// Bind a per-file structural matcher session over any live `SyntaxTreeServicePort`.
pub trait MatcherServicePort: Send + Sync {
    /// Instrumentation kit retained by this matcher for per-session timing and measurement.
    type Kit: Instruments;

    /// Per-file session handle borrowing `&'a Self`, `&'a mut MatcherScratch`, and `&'a T`,
    /// monomorphized over zero-cost `O: MatcherObserver`.
    type Session<'a, T: SyntaxTreeServicePort + 'a, O: MatcherObserver>: MatcherSessionServicePort<T::Node, O>
        + From<(&'a Self, &'a mut MatcherScratch, &'a T, O)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker matcher scratch buffers.
    fn new_scratch(&self) -> MatcherScratch;

    /// Borrow the injected instrumentation kit for per-file session construction.
    fn kit(&self) -> &Self::Kit;
}
