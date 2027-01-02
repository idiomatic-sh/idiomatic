//! Contract for the zero-alloc flat register VM structural matcher.

use super::types::{MatchScratch, RootTokenCache, TokenRootAnchor, VmMatchTarget};
use crate::direct_match::concepts::decision_dag::interface::DagResumeHit;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, LexicalNoNode};
use crate::direct_match::schema::{CompiledClause, DirectProgram};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

/// Per-file bound matcher session borrowing one live `SyntaxTreeServicePort` and owning reusable VM state.
pub trait MatcherSessionServicePort<Node> {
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
        target: &mut VmMatchTarget<'_, '_, Node>,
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
        target: &mut VmMatchTarget<'_, '_, Node>,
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
        target: &mut VmMatchTarget<'_, '_, Node>,
        cid: ClauseId,
        anchor: TokenRootAnchor<Node>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError>;
}

/// Per-file bound lexical matcher session borrowing one `LexicalFileServicePort` on a rejected file.
pub trait MatcherLexicalSessionServicePort {
    /// Reset per-program caches when switching `DirectProgram` on the same rejected file.
    fn reset_lexical_program(&mut self);

    /// Match a file or line root span against `clause.vm` and append surviving hits to `target.hits`.
    ///
    /// # Errors
    /// Propagates span or lexical-only invariant failures.
    fn match_lexical_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, LexicalNoNode>,
        cid: ClauseId,
        facts: NodeFacts,
        clause: &CompiledClause,
    ) -> Result<(), WalkError>;

    /// Match a lexical token root against `clause.vm` and append surviving hits to `target.hits`.
    ///
    /// # Errors
    /// Propagates span or lexical-only invariant failures.
    fn match_lexical_token_root(
        &mut self,
        target: &mut VmMatchTarget<'_, '_, LexicalNoNode>,
        cid: ClauseId,
        anchor: TokenRootAnchor<LexicalNoNode>,
        clause: &CompiledClause,
    ) -> Result<(), WalkError>;
}

/// Bind a per-file structural matcher session over any live `SyntaxTreeServicePort`.
pub trait MatcherServicePort: Send + Sync {
    /// Instrumentation kit retained by this matcher for per-session timing and measurement.
    type Kit: Instruments;

    /// Per-file session handle borrowing `&'a Self`, `&'a mut MatchScratch`, and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: MatcherSessionServicePort<T::Node>
        + From<(&'a Self, &'a mut MatchScratch, &'a T)>
    where
        Self: 'a;

    /// Per-file lexical session handle borrowing `&'a Self`, `&'a mut MatchScratch`, and `&'a L`.
    type LexicalSession<'a, L: LexicalFileServicePort + 'a>: MatcherLexicalSessionServicePort
        + From<(&'a Self, &'a mut MatchScratch, &'a L)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker matcher scratch buffers.
    fn new_scratch(&self) -> MatchScratch;

    /// Borrow the injected instrumentation kit for per-file session construction.
    fn matcher_kit(&self) -> &Self::Kit;
}
