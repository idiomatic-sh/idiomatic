//! Test-only no-op `LexicalScopeServicePort` fake for unit tests that do not exercise bindings.

use super::interface::{LexicalScopeServicePort, ScopeSessionServicePort};
#[cfg(test)]
use super::schema::{BuiltinStatus, DeclPlacement, NamespaceId};
use super::schema::{
    AnchorSpan, DeclOutcome, DeclSpec, LexicalSymbolCount, LexicalSymbolId, LexicalSymbolLookup,
    RefSpec, ScopeCount, ScopeId, SemanticAnchorQuery, SymbolResolution,
};
use crate::SyntaxProperty;
use crate::connection::errors::WalkError;
use crate::walk::concepts::lexical_file::interface::LexicalFileServicePort;
#[cfg(test)]
use crate::walk::concepts::syntax_stream::schema::BindingAccess;
use crate::walk::concepts::syntax_stream::schema::SyntaxValue;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
#[cfg(test)]
use crate::walk::concepts::syntax_tree::schema::SemanticEdge;
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_relations::table::types::ByteSpan;
#[cfg(test)]
use ryo_relations::table::types::{NameText, Offset};

/// Test-only `LexicalScopeServicePort` fake returning inert [`NoopScopeSessionService`] handles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoopLexicalScopeService;

/// Test-only `ScopeSessionServicePort` fake tracking scope depth with inert symbol resolution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoopScopeSessionService {
    /// Active scope stack (`ScopeId(0)` at root).
    stack: Vec<ScopeId>,
    /// Next unique scope ordinal assigned by `push_scope`.
    next_id: usize,
}

impl LexicalScopeServicePort for NoopLexicalScopeService {
    type Session = NoopScopeSessionService;

    #[inline]
    fn open(&self, _root_span: ByteSpan) -> Self::Session {
        NoopScopeSessionService {
            stack: vec![ScopeId(0_usize)],
            next_id: 1_usize,
        }
    }
}

impl ScopeSessionServicePort for NoopScopeSessionService {
    #[inline]
    fn current_scope(&self) -> ScopeId {
        self.stack.last().copied().unwrap_or(ScopeId(0_usize))
    }

    #[inline]
    fn push_scope(&mut self, _node_span: ByteSpan) -> ScopeId {
        let id = ScopeId(self.next_id);
        self.next_id = self.next_id.saturating_add(1_usize);
        self.stack.push(id);
        id
    }

    #[inline]
    fn pop_scope(&mut self) -> ScopeId {
        if self.stack.len() > 1_usize {
            let _ = self.stack.pop();
        }
        self.current_scope()
    }

    #[inline]
    fn set_scope(&mut self, scope: ScopeId) {
        if let Some(last) = self.stack.last_mut() {
            *last = scope;
        }
    }

    #[inline]
    fn record_node_scope(&mut self, _node_span: ByteSpan) {}

    #[inline]
    fn declare(&mut self, _spec: DeclSpec<'_>) -> DeclOutcome {
        DeclOutcome::Primary(LexicalSymbolId(0_usize))
    }

    #[inline]
    fn record_ref(&mut self, _spec: RefSpec<'_>) -> SymbolResolution {
        SymbolResolution::Unbound
    }

    #[inline]
    fn query(&self, _span: ByteSpan, _property: SyntaxProperty) -> SyntaxValue {
        SyntaxValue::Absent
    }

    #[inline]
    fn semantic_anchor(&self, _request: SemanticAnchorQuery) -> AnchorSpan {
        AnchorSpan::Absent
    }

    #[inline]
    fn symbol(&self, _id: LexicalSymbolId) -> LexicalSymbolLookup {
        LexicalSymbolLookup::Absent
    }

    #[inline]
    fn symbol_count(&self) -> LexicalSymbolCount {
        LexicalSymbolCount(0_usize)
    }

    #[inline]
    fn scope_count(&self) -> ScopeCount {
        ScopeCount(self.next_id.max(1_usize))
    }
}

/// Test-only `TreeConsumerServicePort` adapter pairing any test consumer `C` with a real `S: LexicalScopeServicePort`.
#[derive(Debug)]
pub struct ScopedTestConsumer<'a, C, S> {
    /// Underlying test consumer collecting walk results.
    pub inner: &'a mut C,
    /// Real or fake lexical scope service supplied to the provider session.
    pub scopes: S,
}

impl<'a, C, S> From<(&'a mut C, S)> for ScopedTestConsumer<'a, C, S> {
    #[inline]
    fn from((inner, scopes): (&'a mut C, S)) -> Self {
        Self { inner, scopes }
    }
}

/// Forwarded `TreeWalkServicePort` session for [`ScopedTestConsumer`].
#[derive(Debug)]
pub struct ScopedTestWalk<W>(W);

impl<'a, 'w, C, S, T> From<(&'w mut ScopedTestConsumer<'a, C, S>, &'w T)>
    for ScopedTestWalk<C::Walk<'w, T>>
where
    C: TreeConsumerServicePort + 'w,
    T: SyntaxTreeServicePort + 'w,
    'a: 'w,
{
    #[inline]
    fn from((consumer, tree): (&'w mut ScopedTestConsumer<'a, C, S>, &'w T)) -> Self {
        Self(C::Walk::from((&mut *consumer.inner, tree)))
    }
}

/// Forwarded rejected-file lexical `TreeWalkServicePort` session for [`ScopedTestConsumer`].
#[derive(Debug)]
pub struct ScopedTestLexicalWalk<W>(W);

impl<'a, 'w, C, S, L> From<(&'w mut ScopedTestConsumer<'a, C, S>, &'w L)>
    for ScopedTestLexicalWalk<C::LexicalWalk<'w, L>>
where
    C: TreeConsumerServicePort + 'w,
    L: LexicalFileServicePort + 'w,
    'a: 'w,
{
    #[inline]
    fn from((consumer, lexical): (&'w mut ScopedTestConsumer<'a, C, S>, &'w L)) -> Self {
        Self(C::LexicalWalk::from((&mut *consumer.inner, lexical)))
    }
}

impl<W: TreeWalkServicePort> TreeWalkServicePort for ScopedTestWalk<W> {
    #[inline]
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.run()
    }
}

impl<W: TreeWalkServicePort> TreeWalkServicePort for ScopedTestLexicalWalk<W> {
    #[inline]
    fn run(&mut self) -> Result<(), WalkError> {
        self.0.run()
    }
}

impl<C, S> TreeConsumerServicePort for ScopedTestConsumer<'_, C, S>
where
    C: TreeConsumerServicePort,
    S: LexicalScopeServicePort,
{
    type Scopes = S;

    #[inline]
    fn lexical_scopes(&self) -> Self::Scopes {
        self.scopes.clone()
    }

    type FlatTreeValidator = C::FlatTreeValidator;

    #[inline]
    fn flat_tree_validator(&self) -> Self::FlatTreeValidator {
        self.inner.flat_tree_validator()
    }

    #[inline]
    fn finish_unreported(&mut self) {
        self.inner.finish_unreported();
    }

    #[inline]
    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        self.inner.syntax_diagnostic(span);
    }

    type Walk<'w, T: SyntaxTreeServicePort + 'w>
        = ScopedTestWalk<C::Walk<'w, T>>
    where
        Self: 'w;

    type LexicalWalk<'w, L: LexicalFileServicePort + 'w>
        = ScopedTestLexicalWalk<C::LexicalWalk<'w, L>>
    where
        Self: 'w;
}

#[test]
fn noop_lexical_scope_fake_answers_inert_defaults() {
    let span = ByteSpan {
        start: Offset(0_u32),
        end: Offset(4_u32),
    };
    let mut session = NoopLexicalScopeService.open(span);
    assert_eq!(session.current_scope(), ScopeId(0_usize));
    assert_eq!(session.push_scope(span), ScopeId(1_usize));
    assert_eq!(session.pop_scope(), ScopeId(0_usize));
    session.set_scope(ScopeId(0_usize));
    session.record_node_scope(span);
    assert_eq!(
        session.declare(DeclSpec {
            namespace: NamespaceId(0_u8),
            name: NameText("x"),
            kind: NameText("variable"),
            decl_span: span,
            node_span: span,
            placement: DeclPlacement::CurrentScope,
        }),
        DeclOutcome::Primary(LexicalSymbolId(0_usize))
    );
    assert_eq!(
        session.record_ref(RefSpec {
            namespace: NamespaceId(0_u8),
            name: NameText("x"),
            span,
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        }),
        SymbolResolution::Unbound
    );
    assert_eq!(
        session.query(span, SyntaxProperty::BindingKind),
        SyntaxValue::Absent
    );
    assert_eq!(
        session.semantic_anchor(SemanticAnchorQuery {
            span,
            edge: SemanticEdge::Declaration,
        }),
        AnchorSpan::Absent
    );
    assert_eq!(
        session.symbol(LexicalSymbolId(0_usize)),
        LexicalSymbolLookup::Absent
    );
    assert_eq!(session.symbol_count(), LexicalSymbolCount(0_usize));
    assert_eq!(session.scope_count(), ScopeCount(2_usize));
}
