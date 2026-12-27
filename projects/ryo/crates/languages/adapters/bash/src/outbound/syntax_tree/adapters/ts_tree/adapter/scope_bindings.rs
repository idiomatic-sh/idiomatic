//! Lazy lexical-scope and binding resolution for `TsTreeReader` in Bash.

use super::super::passes::bindings::{self, NAMESPACE_VAR};
use super::super::schemas;
use super::super::types::{BashBindings, BashNode, BindingCategory, ScopeAction};
use super::{TreePoint, TsTreeReader};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, RefSpec,
    SemanticAnchorQuery, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{ByteSpan, Instruments, NameText};

/// Fields unpacked from `ScopeAction::RefOrDeclare`.
struct RefOrDeclare<'ast> {
    /// Identifier name text.
    name: &'ast str,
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
    anchor: BashNode<'ast>,
}

impl<'ast, S> BashBindings<'ast, S>
where
    S: LexicalScopeServicePort,
{
    /// Record a `RefOrDeclare` action into `self.scope`, preserving primary anchors.
    fn apply_ref_or_declare(&mut self, req: &RefOrDeclare<'ast>) {
        self.scope.record_node_scope(req.decl_span);
        let probe = RefSpec {
            namespace: NAMESPACE_VAR,
            name: NameText::from(req.name),
            span: req.decl_span,
            access: BindingAccess::Declaration,
            builtin: req.builtin,
        };
        if matches!(self.scope.record_ref(probe), SymbolResolution::Symbol(_)) {
            match self.scope.record_ref(RefSpec {
                namespace: NAMESPACE_VAR,
                name: NameText::from(req.name),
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
            name: NameText::from(req.name),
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
    fn apply_action(&mut self, action: &ScopeAction<'ast>) {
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
                    name: NameText::from(name),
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
                name: NameText::from(name),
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
                        name: NameText::from(name),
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

impl<'ast, I, G, F, S> TsTreeReader<'ast, I, G, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    pub(super) fn ensure_bindings(&self) -> &BashBindings<'ast, S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TreePoint::Bindings.into(), || {
                let root_span =
                    schemas::node_span(self.tree.root_node(), self.root_id, self.source_len);
                let scope = (self.scope_factory)(self.instruments.clone(), root_span);
                let actions = bindings::collect_binding_actions(
                    self.tree,
                    self.source,
                    self.source_len,
                    self.tables,
                );
                let mut bindings = BashBindings {
                    scope,
                    anchors: FxHashMap::with_hasher(FxBuildHasher),
                };
                for action in &actions {
                    bindings.apply_action(action);
                }
                bindings
            })
        })
    }
}
