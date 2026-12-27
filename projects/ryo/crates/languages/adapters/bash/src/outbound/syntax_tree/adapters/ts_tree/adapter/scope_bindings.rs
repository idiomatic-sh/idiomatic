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

/// Record a `RefOrDeclare` action into `scope`, preserving primary anchors.
fn apply_ref_or_declare<'ast, S>(
    scope: &mut S,
    anchors: &mut FxHashMap<ByteSpan, BashNode<'ast>>,
    req: &RefOrDeclare<'ast>,
) where
    S: LexicalScopeServicePort,
{
    scope.record_node_scope(req.decl_span);
    let probe = RefSpec {
        namespace: NAMESPACE_VAR,
        name: NameText::from(req.name),
        span: req.decl_span,
        access: BindingAccess::Declaration,
        builtin: req.builtin,
    };
    if matches!(scope.record_ref(probe), SymbolResolution::Symbol(_)) {
        match scope.record_ref(RefSpec {
            namespace: NAMESPACE_VAR,
            name: NameText::from(req.name),
            span: req.decl_span,
            access: req.ref_access,
            builtin: req.builtin,
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    } else if let DeclOutcome::Primary(_) = scope.declare(DeclSpec {
        namespace: NAMESPACE_VAR,
        name: NameText::from(req.name),
        kind: NameText::from(req.category),
        decl_span: req.decl_span,
        node_span: req.node_span,
        placement: req.placement,
    }) {
        anchors.extend([(req.node_span, req.anchor)]);
    } else {
        // Redeclaration keeps the primary anchor.
    }
}

/// Apply one collected Bash scope action to `scope` and `anchors`.
fn apply_scope_action<'ast, S>(
    scope: &mut S,
    anchors: &mut FxHashMap<ByteSpan, BashNode<'ast>>,
    action: &ScopeAction<'ast>,
) where
    S: LexicalScopeServicePort,
{
    match *action {
        ScopeAction::PushScope(span) => {
            let prev = scope.current_scope();
            let pushed = scope.push_scope(span);
            debug_assert!(pushed != prev, "pushed scope must differ from parent");
        }
        ScopeAction::PopScope => {
            let prev = scope.current_scope();
            let restored = scope.pop_scope();
            debug_assert!(
                restored != prev || prev == LexicalScopeId(0_usize),
                "popped scope must restore parent",
            );
        }
        ScopeAction::RecordNodeScope(span) => scope.record_node_scope(span),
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
            if let DeclOutcome::Primary(_) = scope.declare(spec) {
                anchors.extend([(node_span, anchor)]);
            }
        }
        ScopeAction::RecordRef {
            namespace,
            name,
            span,
            access,
            builtin,
        } => match scope.record_ref(RefSpec {
            namespace,
            name: NameText::from(name),
            span,
            access,
            builtin,
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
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
        } => apply_ref_or_declare(
            scope,
            anchors,
            &RefOrDeclare {
                name,
                decl_span,
                node_span,
                ref_access,
                category,
                placement,
                builtin,
                anchor,
            },
        ),
        ScopeAction::ArithReadIfUndeclared {
            name,
            span,
            builtin,
        } => {
            let query = SemanticAnchorQuery {
                span,
                edge: SemanticEdge::Declaration,
            };
            if scope.semantic_anchor(query) == AnchorSpan::Absent {
                scope.record_node_scope(span);
                match scope.record_ref(RefSpec {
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
                let mut scope = (self.scope_factory)(self.instruments.clone(), root_span);
                let actions = bindings::collect_binding_actions(
                    self.tree,
                    self.source,
                    self.source_len,
                    self.tables,
                );
                let mut anchors = FxHashMap::with_hasher(FxBuildHasher);
                for action in &actions {
                    apply_scope_action(&mut scope, &mut anchors, action);
                }
                BashBindings { scope, anchors }
            })
        })
    }
}
