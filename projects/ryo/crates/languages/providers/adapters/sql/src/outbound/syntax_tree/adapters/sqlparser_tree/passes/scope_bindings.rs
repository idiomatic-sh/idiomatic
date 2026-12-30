//! Lazy lexical-scope action replay into `SqlBindings`.

use super::super::types::{SqlBindings, SqlNode, SqlScopeAction};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, RefSpec,
    SemanticAnchorQuery, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SemanticEdge};
use ryo_language::{ByteSpan, NameText, SyntaxProperty};

impl<S> SqlBindings<S>
where
    S: LexicalScopeServicePort,
{
    /// Replay one pure-data `SqlScopeAction` into `self.scope` and `self.anchors`.
    pub(in super::super) fn apply_action(&mut self, action: SqlScopeAction) {
        match action {
            SqlScopeAction::PushScope(span) => {
                let prev = self.scope.current_scope();
                let pushed = self.scope.push_scope(span);
                debug_assert!(pushed != prev, "pushed scope must differ from parent");
            }
            SqlScopeAction::PopScope => {
                let prev = self.scope.current_scope();
                let restored = self.scope.pop_scope();
                debug_assert!(
                    restored != prev || prev == LexicalScopeId(0_usize),
                    "popped scope must restore parent"
                );
            }
            SqlScopeAction::Declare {
                namespace,
                name,
                kind,
                span,
                anchor,
            } => match self.scope.declare(DeclSpec {
                namespace,
                name: NameText::from(name.0.as_ref()),
                kind: NameText::from(<&'static str>::from(kind)),
                decl_span: span,
                node_span: span,
                placement: DeclPlacement::CurrentScope,
            }) {
                DeclOutcome::Primary(_) => {
                    self.anchors.extend([(span, anchor)]);
                }
                DeclOutcome::Redeclared(_) => {}
            },
            SqlScopeAction::RecordRef {
                namespace,
                name,
                span,
            } => match self.scope.record_ref(RefSpec {
                namespace,
                name: NameText::from(name.0.as_ref()),
                span,
                access: BindingAccess::Read,
                builtin: BuiltinStatus::User,
            }) {
                SymbolResolution::Symbol(_)
                | SymbolResolution::Builtin
                | SymbolResolution::Unbound => {}
            },
        }
    }

    /// Resolve a `BindingState` fact, normalizing self-anchored declarations to `UniqueDeclaration`.
    pub(in super::super) fn binding_state(&self, span: ByteSpan) -> SyntaxValue {
        let value = self.scope.query(span, SyntaxProperty::BindingState);
        if value == SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
            && self.scope.query(span, SyntaxProperty::BindingAccess)
                == SyntaxValue::BindingAccess(BindingAccess::Declaration)
            && self.scope.semantic_anchor(SemanticAnchorQuery {
                span,
                edge: SemanticEdge::Declaration,
            }) == AnchorSpan::Found(span)
        {
            return SyntaxValue::BindingState(BindingState::UniqueDeclaration);
        }
        value
    }

    /// Resolve a `BindingDeclaration` byte offset fact.
    pub(in super::super) fn binding_declaration(&self, span: ByteSpan) -> SyntaxValue {
        let AnchorSpan::Found(decl_span) = self.scope.semantic_anchor(SemanticAnchorQuery {
            span,
            edge: SemanticEdge::Declaration,
        }) else {
            return SyntaxValue::Absent;
        };
        SyntaxValue::Number(i64::from(u32::from(decl_span.start)).into())
    }

    /// Resolve a semantic edge from `node` at `span` to its canonical target `SqlNode`.
    pub(in super::super) fn resolve_edge(
        &self,
        node: SqlNode,
        span: ByteSpan,
        edge: SemanticEdge,
    ) -> NodeLookup<SqlNode> {
        let AnchorSpan::Found(target_span) = self
            .scope
            .semantic_anchor(SemanticAnchorQuery { span, edge })
        else {
            return NodeLookup::Absent;
        };
        let Some(&target) = self.anchors.get(&target_span) else {
            return NodeLookup::Absent;
        };
        if edge == SemanticEdge::Declaration && target == node {
            return NodeLookup::Absent;
        }
        NodeLookup::Found(target)
    }
}
