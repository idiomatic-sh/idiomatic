//! Port contract for building and querying a language-neutral lexical scope table.

use super::schema::{
    AnchorSpan, DeclOutcome, DeclSpec, LexicalSymbolCount, LexicalSymbolId, LexicalSymbolLookup,
    RefSpec, ScopeCount, ScopeId, SemanticAnchorQuery, SymbolResolution,
};
use crate::SyntaxProperty;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_relations::table::types::ByteSpan;

/// Reusable per-provider service opening fresh [`ScopeSessionServicePort`] handles per file.
pub trait LexicalScopeServicePort: Clone + Send + Sync + 'static {
    /// Concrete per-file lexical scope table handle opened by this service.
    type Session: ScopeSessionServicePort + 'static;

    /// Open a fresh lexical scope table initialized with root scope `0` covering `root_span`.
    fn open(&self, root_span: ByteSpan) -> Self::Session;
}

/// Arena-backed lexical scope and binding handle answering `Binding*`, `ScopeId`, and `SemanticEdge`.
pub trait ScopeSessionServicePort {
    /// Currently active lexical scope.
    fn current_scope(&self) -> ScopeId;

    /// Push a new child scope nested inside the current scope and attach `node_span` to it.
    fn push_scope(&mut self, node_span: ByteSpan) -> ScopeId;

    /// Pop back to the enclosing parent scope (no-op at root scope `0`).
    fn pop_scope(&mut self) -> ScopeId;

    /// Switch the active scope to an already-created [`ScopeId`].
    fn set_scope(&mut self, scope: ScopeId);

    /// Record the owning lexical scope of an AST node span (`SyntaxProperty::ScopeId`).
    fn record_node_scope(&mut self, node_span: ByteSpan);

    /// Declare (or redeclare) a lexical binding in the active scope according to `spec`.
    fn declare(&mut self, spec: DeclSpec<'_>) -> DeclOutcome;

    /// Resolve and record an identifier reference (read / write / read-write) in the active scope.
    fn record_ref(&mut self, spec: RefSpec<'_>) -> SymbolResolution;

    /// Answer a `Binding*` or `ScopeId` syntax property for the AST node at `span`.
    fn query(&self, span: ByteSpan, property: SyntaxProperty) -> SyntaxValue;

    /// Resolve an O(1) `SemanticEdge::{Declaration, Shadowed}` target AST span.
    fn semantic_anchor(&self, request: SemanticAnchorQuery) -> AnchorSpan;

    /// Inspect a declared symbol by [`LexicalSymbolId`].
    fn symbol(&self, id: LexicalSymbolId) -> LexicalSymbolLookup;

    /// Total number of declared lexical symbols in this file.
    fn symbol_count(&self) -> LexicalSymbolCount;

    /// Total number of lexical scopes in this file (always `>= 1`).
    fn scope_count(&self) -> ScopeCount;
}
