//! Lazy lexical-scope action replay for `BashBindings`.

use super::super::constants::{CAT_EXPORT, CAT_FUNCTION, CAT_LOCAL, CAT_READONLY, CAT_VARIABLE};
use super::super::types::{BashBindings, BashNode, BindingCategory, ScopeAction, SymbolName};
use super::bindings_steps::NAMESPACE_VAR;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, RefSpec,
    SemanticAnchorQuery, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{ByteSpan, NameText};

impl From<BindingCategory> for NameText<'static> {
    fn from(category: BindingCategory) -> Self {
        NameText::from(match category {
            BindingCategory::Function => CAT_FUNCTION,
            BindingCategory::Variable => CAT_VARIABLE,
            BindingCategory::Local => CAT_LOCAL,
            BindingCategory::Export => CAT_EXPORT,
            BindingCategory::Readonly => CAT_READONLY,
        })
    }
}

/// Fields unpacked from `ScopeAction::RefOrDeclare`.
struct RefOrDeclare<'ast> {
    /// Identifier name text.
    name: SymbolName<'ast>,
    /// Span of the identifier occurrence.
    decl_span: ByteSpan,
    /// Span of the owning declaration AST node.
    node_span: ByteSpan,
    /// Access mode used if the name already resolves in scope.
    ref_access: BindingAccess,
    /// Semantic binding category if newly declared.
    category: BindingCategory,
    /// Scope placement if newly declared.
    placement: DeclPlacement,
    /// Whether this name is a shell builtin.
    builtin: BuiltinStatus,
    /// AST node anchor stored for primary declarations.
    anchor: BashNode,
}

impl<S> BashBindings<S>
where
    S: LexicalScopeServicePort,
{
    /// Record a `RefOrDeclare` action into `self.scope`, preserving primary anchors.
    fn apply_ref_or_declare(&mut self, req: &RefOrDeclare<'_>) {
        self.scope.record_node_scope(req.decl_span);
        let probe = RefSpec {
            namespace: NAMESPACE_VAR,
            name: NameText::from(req.name.0),
            span: req.decl_span,
            access: BindingAccess::Declaration,
            builtin: req.builtin,
        };
        if matches!(self.scope.record_ref(probe), SymbolResolution::Symbol(_)) {
            match self.scope.record_ref(RefSpec {
                namespace: NAMESPACE_VAR,
                name: NameText::from(req.name.0),
                span: req.decl_span,
                access: req.ref_access,
                builtin: req.builtin,
            }) {
                SymbolResolution::Symbol(_)
                | SymbolResolution::Builtin
                | SymbolResolution::Unbound => {}
            }
        } else if let DeclOutcome::Primary(_) = self.scope.declare(DeclSpec {
            namespace: NAMESPACE_VAR,
            name: NameText::from(req.name.0),
            kind: NameText::from(req.category),
            decl_span: req.decl_span,
            node_span: req.node_span,
            placement: req.placement,
        }) {
            self.anchors.extend([(req.node_span, req.anchor)]);
        } else {
            // Redeclaration keeps the primary anchor.
        }
    }

    /// Apply one collected Bash scope action to `self.scope` and `self.anchors`.
    pub(in super::super) fn apply_action(&mut self, action: &ScopeAction<'_>) {
        match *action {
            ScopeAction::PushScope(span) => {
                let prev = self.scope.current_scope();
                let pushed = self.scope.push_scope(span);
                debug_assert!(pushed != prev, "pushed scope must differ from parent");
            }
            ScopeAction::PopScope => {
                let prev = self.scope.current_scope();
                let restored = self.scope.pop_scope();
                debug_assert!(
                    restored != prev || prev == LexicalScopeId(0_usize),
                    "popped scope must restore parent",
                );
            }
            ScopeAction::RecordNodeScope(span) => self.scope.record_node_scope(span),
            ScopeAction::Declare {
                namespace,
                name,
                category,
                decl_span,
                node_span,
                placement,
                anchor,
            } => {
                let spec = DeclSpec {
                    namespace,
                    name: NameText::from(name.0),
                    kind: NameText::from(category),
                    decl_span,
                    node_span,
                    placement,
                };
                if let DeclOutcome::Primary(_) = self.scope.declare(spec) {
                    self.anchors.extend([(node_span, anchor)]);
                }
            }
            ScopeAction::RecordRef {
                namespace,
                name,
                span,
                access,
                builtin,
            } => match self.scope.record_ref(RefSpec {
                namespace,
                name: NameText::from(name.0),
                span,
                access,
                builtin,
            }) {
                SymbolResolution::Symbol(_)
                | SymbolResolution::Builtin
                | SymbolResolution::Unbound => {}
            },
            ScopeAction::RefOrDeclare {
                name,
                decl_span,
                node_span,
                ref_access,
                category,
                placement,
                builtin,
                anchor,
            } => self.apply_ref_or_declare(&RefOrDeclare {
                name,
                decl_span,
                node_span,
                ref_access,
                category,
                placement,
                builtin,
                anchor,
            }),
            ScopeAction::ArithReadIfUndeclared {
                name,
                span,
                builtin,
            } => {
                let query = SemanticAnchorQuery {
                    span,
                    edge: SemanticEdge::Declaration,
                };
                if self.scope.semantic_anchor(query) == AnchorSpan::Absent {
                    self.scope.record_node_scope(span);
                    match self.scope.record_ref(RefSpec {
                        namespace: NAMESPACE_VAR,
                        name: NameText::from(name.0),
                        span,
                        access: BindingAccess::Read,
                        builtin,
                    }) {
                        SymbolResolution::Symbol(_)
                        | SymbolResolution::Builtin
                        | SymbolResolution::Unbound => {}
                    }
                }
            }
        }
    }
}
