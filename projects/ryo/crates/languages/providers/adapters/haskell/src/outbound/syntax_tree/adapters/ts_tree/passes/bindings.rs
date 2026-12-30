//! Lazy per-file Haskell lexical scope and binding pass producing pure `ScopeAction`s.

use super::super::constants::PRELUDE_EXPORTS;
use super::super::schemas;
use super::super::types::{
    BindingCategory, HsNode, HsText, NodeSlot, PreludeIdent, ScopeAction, SourceText, SynthScopeId,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, DeclSpec, NamespaceId, RefSpec,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, NameText, Offset};
use ryo_parser::FlatNode;
use ryo_parser_haskell::{HaskellField, HaskellNodeKind};

/// Single value namespace for Haskell lexical bindings.
pub(in super::super) const HS_NAMESPACE: NamespaceId = NamespaceId(0);

/// Anchor selection for pattern-bound variables.
#[derive(Clone, Copy)]
enum PatternAnchor {
    /// Use each bound variable node itself as its declaration anchor.
    SelfNode,
    /// Use the enclosing declaration node (`bind` or `generator`) as the anchor.
    Enclosing(HsNode),
}

/// Explicit heap worklist item replacing mutual recursion in Haskell binding collection.
enum HsWork {
    /// Visit one Haskell syntax node in lexical scope order.
    Visit(HsNode),
    /// Schedule all direct AST child productions of a node in grammar order.
    VisitChildren(HsNode),
    /// Declare variable identifiers inside a pattern node (and visit any `view_pattern` expr).
    DeclarePattern {
        /// Current pattern node.
        node: HsNode,
        /// Declaration anchor selection mode.
        anchor_mode: PatternAnchor,
        /// Binding category applied to declared identifiers.
        category: BindingCategory,
    },
    /// Schedule hoisting of all declarations inside a `declarations` or `local_binds` block.
    HoistDeclBlock(HsNode),
    /// Hoist one `function` or `bind` declaration inside a declaration block.
    HoistDecl(HsNode),
    /// Leave the active lexical scope.
    PopScope,
}

/// Pure-data Haskell walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
struct Builder<'ast> {
    /// Validated flat preorder nodes.
    nodes: &'ast [FlatNode<HaskellNodeKind, HaskellField>],
    /// Source text.
    source: SourceText<'ast>,
    /// Prelude export names for builtin classification.
    prelude: FxHashSet<PreludeIdent>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: SynthScopeId,
    /// Explicit LIFO traversal worklist.
    stack: Vec<HsWork>,
    /// Ordered pure-data scope and binding actions.
    actions: Vec<ScopeAction<'ast>>,
}

/// Collect ordered Haskell lexical scope and binding actions over validated `nodes`.
pub(in super::super) fn collect_binding_actions<'ast>(
    nodes: &'ast [FlatNode<HaskellNodeKind, HaskellField>],
    source: SourceText<'ast>,
) -> Vec<ScopeAction<'ast>> {
    let root = HsNode(0_u32);
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([schemas::node_span(nodes, root)]);
    let mut builder = Builder {
        nodes,
        source,
        prelude: PRELUDE_EXPORTS.iter().copied().map(PreludeIdent).collect(),
        scope_spans,
        synth_scope: SynthScopeId(0_u32),
        stack: Vec::with_capacity(64_usize),
        actions: Vec::with_capacity(64_usize),
    };
    builder.push_visit_children(root);
    while let Some(work) = builder.stack.pop() {
        match work {
            HsWork::Visit(node) => {
                let kind = schemas::require_node(builder.nodes, node).kind();
                if kind == HaskellNodeKind::Function {
                    builder.step_function(node);
                } else if kind == HaskellNodeKind::Lambda {
                    builder.step_lambda(node);
                } else if kind == HaskellNodeKind::Alternative {
                    builder.step_alternative(node);
                } else if kind == HaskellNodeKind::LetIn {
                    builder.step_let_in(node);
                } else if matches!(kind, HaskellNodeKind::Do | HaskellNodeKind::Rec) {
                    builder.step_do(node);
                } else if kind == HaskellNodeKind::ListComprehension {
                    builder.step_comprehension(node);
                } else if kind == HaskellNodeKind::Bind {
                    builder.step_bind(node);
                } else {
                    builder.step_visit_other(node);
                }
            }
            HsWork::VisitChildren(node) => builder.push_visit_children(node),
            HsWork::DeclarePattern {
                node,
                anchor_mode,
                category,
            } => builder.step_declare_pattern(node, anchor_mode, category),
            HsWork::HoistDeclBlock(block) => builder.push_hoist_decl_block(block),
            HsWork::HoistDecl(decl) => builder.step_hoist_decl(decl),
            HsWork::PopScope => builder.actions.push(ScopeAction::PopScope),
        }
    }
    builder.actions
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    target: HsNode,
    ancestors: &mut Vec<HsNode>,
) {
    if target.0 == 0_u32 {
        return;
    }
    let Some(&root_flat) = nodes.first() else {
        return;
    };
    let mut cur = 0_u32;
    let mut cur_end = u32::from(root_flat.subtree_end());
    if target.0 >= cur_end {
        return;
    }
    let mut scan = 1_u32;
    while scan < cur_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(scan)) else {
            break;
        };
        let cend = u32::from(cflat.subtree_end());
        if target.0 < cend {
            ancestors.push(HsNode(cur));
            if scan == target.0 {
                break;
            }
            cur = scan;
            cur_end = cend;
            scan = cur.saturating_add(1_u32);
        } else {
            scan = cend;
        }
    }
}

impl Builder<'_> {
    /// Push `HsWork::Visit` for direct AST child productions of `node` in grammar-order pop sequence.
    fn push_visit_children(&mut self, node: HsNode) {
        let pflat = schemas::require_node(self.nodes, node);
        let pend = u32::from(pflat.subtree_end());
        let base = self.stack.len();
        let mut idx = node.0.saturating_add(1_u32);
        while idx < pend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            self.stack.push(HsWork::Visit(HsNode(idx)));
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push `HsWork::DeclarePattern` for direct AST child productions of `node` in grammar-order pop sequence.
    fn push_pattern_children(
        &mut self,
        node: HsNode,
        anchor_mode: PatternAnchor,
        category: BindingCategory,
    ) {
        let pflat = schemas::require_node(self.nodes, node);
        let pend = u32::from(pflat.subtree_end());
        let base = self.stack.len();
        let mut idx = node.0.saturating_add(1_u32);
        while idx < pend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            self.stack.push(HsWork::DeclarePattern {
                node: HsNode(idx),
                anchor_mode,
                category,
            });
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push `HsWork::HoistDecl` for direct `Function` and `Bind` children of `block` in grammar order.
    fn push_hoist_decl_block(&mut self, block: HsNode) {
        let pflat = schemas::require_node(self.nodes, block);
        let pend = u32::from(pflat.subtree_end());
        let base = self.stack.len();
        let mut idx = block.0.saturating_add(1_u32);
        while idx < pend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            if matches!(
                cflat.kind(),
                HaskellNodeKind::Function | HaskellNodeKind::Bind
            ) {
                self.stack.push(HsWork::HoistDecl(HsNode(idx)));
            }
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push a lexical scope for `node`.
    fn push_scope(&mut self, node: HsNode) {
        let raw_span = schemas::node_span(self.nodes, node);
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = SynthScopeId(self.synth_scope.0.saturating_add(1_u32));
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope.0)),
                end: Offset::from(u32::MAX),
            }
        };
        self.actions.push(ScopeAction::PushScope(scope_span));
    }

    /// Record `node`'s owning scope when no same-span child or existing scope owns that span.
    fn record_scope(&mut self, node: HsNode, span: ByteSpan) {
        if self.scope_spans.contains(&span) {
            return;
        }
        let flat = schemas::require_node(self.nodes, node);
        let fend = u32::from(flat.subtree_end());
        let mut idx = node.0.saturating_add(1_u32);
        while idx < fend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            if cflat.start() == flat.start() && cflat.end() == flat.end() {
                return;
            }
            idx = u32::from(cflat.subtree_end());
        }
        self.actions.push(ScopeAction::RecordNodeScope(span));
    }
}

impl<'ast> Builder<'ast> {
    /// Declare `name` in the current scope and register `anchor` for O(1) `semantic_edge`.
    fn declare_sym(
        &mut self,
        name: HsText<'ast>,
        decl_span: ByteSpan,
        anchor: HsNode,
        category: BindingCategory,
    ) {
        let node_span = schemas::node_span(self.nodes, anchor);
        self.actions.push(ScopeAction::Declare {
            name,
            category,
            decl_span,
            node_span,
            anchor,
        });
    }

    /// Record a variable read occurrence at `node` when not already a declaration anchor.
    fn record_read(&mut self, node: HsNode) {
        let flat = schemas::require_node(self.nodes, node);
        let span = schemas::flat_span(flat);
        let name = schemas::flat_text(flat, self.source);
        let builtin = if self.prelude.contains(name.0) {
            BuiltinStatus::Builtin
        } else {
            BuiltinStatus::User
        };
        self.actions.push(ScopeAction::ReadIfUndeclared {
            name,
            span,
            builtin,
        });
    }

    /// Declare variable identifiers bound inside one pattern node and schedule its children.
    fn step_declare_pattern(
        &mut self,
        node: HsNode,
        anchor_mode: PatternAnchor,
        category: BindingCategory,
    ) {
        let flat = schemas::require_node(self.nodes, node);
        if flat.kind() == HaskellNodeKind::Variable {
            let name = schemas::flat_text(flat, self.source);
            if !name.0.is_empty() {
                let span = schemas::flat_span(flat);
                let anchor = match anchor_mode {
                    PatternAnchor::SelfNode => node,
                    PatternAnchor::Enclosing(enclosing) => enclosing,
                };
                self.declare_sym(name, span, anchor, category);
            }
            return;
        }
        if flat.kind() == HaskellNodeKind::ViewPattern {
            if let NodeSlot::Present(inner_pat) =
                schemas::child_by_field(self.nodes, node, HaskellField::Pattern)
            {
                self.stack.push(HsWork::DeclarePattern {
                    node: inner_pat,
                    anchor_mode,
                    category,
                });
            }
            if let NodeSlot::Present(expr) =
                schemas::child_by_field(self.nodes, node, HaskellField::Expression)
            {
                self.stack.push(HsWork::Visit(expr));
            }
            return;
        }
        self.push_pattern_children(node, anchor_mode, category);
    }

    /// Hoist one `Function` or `Bind` declaration inside a `Declarations` or `LocalBinds` block.
    fn step_hoist_decl(&mut self, decl: HsNode) {
        let flat = schemas::require_node(self.nodes, decl);
        if flat.kind() == HaskellNodeKind::Function {
            if let NodeSlot::Present(name_node) =
                schemas::child_by_field(self.nodes, decl, HaskellField::Name)
            {
                let name = schemas::node_text(self.nodes, name_node, self.source);
                if !name.0.is_empty() {
                    let span = schemas::node_span(self.nodes, name_node);
                    self.declare_sym(name, span, decl, BindingCategory::Function);
                }
            }
        } else if flat.kind() == HaskellNodeKind::Bind {
            if let NodeSlot::Present(name_node) =
                schemas::child_by_field(self.nodes, decl, HaskellField::Name)
            {
                let name = schemas::node_text(self.nodes, name_node, self.source);
                if !name.0.is_empty() {
                    let span = schemas::node_span(self.nodes, name_node);
                    self.declare_sym(name, span, decl, BindingCategory::Variable);
                }
            } else if let NodeSlot::Present(pat_node) =
                schemas::child_by_field(self.nodes, decl, HaskellField::Pattern)
            {
                self.stack.push(HsWork::DeclarePattern {
                    node: pat_node,
                    anchor_mode: PatternAnchor::Enclosing(decl),
                    category: BindingCategory::Variable,
                });
            } else {
                // Other bind shapes carry neither a direct name nor pattern.
            }
        } else {
            // Non-value declarations do not bind term variables.
        }
    }

    /// Visit a non-scope-introducing Haskell syntax node in lexical scope order.
    fn step_visit_other(&mut self, node: HsNode) {
        let flat = schemas::require_node(self.nodes, node);
        let span = schemas::flat_span(flat);
        self.record_scope(node, span);

        if matches!(
            flat.kind(),
            HaskellNodeKind::Qualified
                | HaskellNodeKind::Import
                | HaskellNodeKind::Header
                | HaskellNodeKind::Signature
                | HaskellNodeKind::DataType
                | HaskellNodeKind::Newtype
                | HaskellNodeKind::TypeSynonym
                | HaskellNodeKind::Fixity
                | HaskellNodeKind::Pragma
        ) {
            // Skip non-expression declarations and qualified identifiers.
        } else if flat.kind() == HaskellNodeKind::Variable {
            self.record_read(node);
        } else if flat.kind() == HaskellNodeKind::Declarations {
            self.stack.push(HsWork::VisitChildren(node));
            self.stack.push(HsWork::HoistDeclBlock(node));
        } else {
            self.push_visit_children(node);
        }
    }

    /// Schedule a `Function` equation: introduce parameter scope + hoist `where` local binds.
    fn step_function(&mut self, node: HsNode) {
        let binds = schemas::child_by_field(self.nodes, node, HaskellField::Binds);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let NodeSlot::Present(binds_node) = binds {
            self.stack.push(HsWork::VisitChildren(binds_node));
        }
        // Visit all `HaskellField::Match` children in source order.
        let flat = schemas::require_node(self.nodes, node);
        let fend = u32::from(flat.subtree_end());
        let base = self.stack.len();
        let mut idx = node.0.saturating_add(1_u32);
        while idx < fend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            if cflat.field() == HaskellField::Match {
                self.stack.push(HsWork::Visit(HsNode(idx)));
            }
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
        if let NodeSlot::Present(binds_node) = binds {
            self.stack.push(HsWork::HoistDeclBlock(binds_node));
        }
        if let NodeSlot::Present(pats) =
            schemas::child_by_field(self.nodes, node, HaskellField::Patterns)
        {
            self.stack.push(HsWork::DeclarePattern {
                node: pats,
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
        if let NodeSlot::Present(pat) =
            schemas::child_by_field(self.nodes, node, HaskellField::Pattern)
        {
            self.stack.push(HsWork::DeclarePattern {
                node: pat,
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
    }

    /// Schedule a `Lambda` expression: introduce parameter scope, then visit body expression.
    fn step_lambda(&mut self, node: HsNode) {
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let NodeSlot::Present(expr) =
            schemas::child_by_field(self.nodes, node, HaskellField::Expression)
        {
            self.stack.push(HsWork::Visit(expr));
        }
        if let NodeSlot::Present(pats) =
            schemas::child_by_field(self.nodes, node, HaskellField::Patterns)
        {
            self.stack.push(HsWork::DeclarePattern {
                node: pats,
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
        if let NodeSlot::Present(pat) =
            schemas::child_by_field(self.nodes, node, HaskellField::Pattern)
        {
            self.stack.push(HsWork::DeclarePattern {
                node: pat,
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
    }

    /// Schedule a `case` / `\case` alternative: introduce pattern scope + `where` local binds.
    fn step_alternative(&mut self, node: HsNode) {
        let binds = schemas::child_by_field(self.nodes, node, HaskellField::Binds);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let NodeSlot::Present(binds_node) = binds {
            self.stack.push(HsWork::VisitChildren(binds_node));
        }
        let flat = schemas::require_node(self.nodes, node);
        let fend = u32::from(flat.subtree_end());
        let base = self.stack.len();
        let mut idx = node.0.saturating_add(1_u32);
        while idx < fend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            if cflat.field() == HaskellField::Match {
                self.stack.push(HsWork::Visit(HsNode(idx)));
            }
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
        if let NodeSlot::Present(binds_node) = binds {
            self.stack.push(HsWork::HoistDeclBlock(binds_node));
        }
        if let NodeSlot::Present(pats) =
            schemas::child_by_field(self.nodes, node, HaskellField::Patterns)
        {
            self.stack.push(HsWork::DeclarePattern {
                node: pats,
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
        if let NodeSlot::Present(pat) =
            schemas::child_by_field(self.nodes, node, HaskellField::Pattern)
        {
            self.stack.push(HsWork::DeclarePattern {
                node: pat,
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
    }

    /// Schedule a `LetIn` expression with mutually recursive `LocalBinds`.
    fn step_let_in(&mut self, node: HsNode) {
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let NodeSlot::Present(expr) =
            schemas::child_by_field(self.nodes, node, HaskellField::Expression)
        {
            self.stack.push(HsWork::Visit(expr));
        }
        if let NodeSlot::Present(binds) =
            schemas::child_by_field(self.nodes, node, HaskellField::Binds)
        {
            self.stack.push(HsWork::VisitChildren(binds));
            self.stack.push(HsWork::HoistDeclBlock(binds));
        }
    }

    /// Schedule a `Do` or `Rec` block sequentially so `x <- e` binds `x` for subsequent statements.
    fn step_do(&mut self, node: HsNode) {
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        let flat = schemas::require_node(self.nodes, node);
        let fend = u32::from(flat.subtree_end());
        let base = self.stack.len();
        let mut idx = node.0.saturating_add(1_u32);
        while idx < fend {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            let stmt = HsNode(idx);
            if cflat.kind() == HaskellNodeKind::Bind {
                if let NodeSlot::Present(expr) =
                    schemas::child_by_field(self.nodes, stmt, HaskellField::Expression)
                {
                    self.stack.push(HsWork::Visit(expr));
                }
                if let NodeSlot::Present(pat) =
                    schemas::child_by_field(self.nodes, stmt, HaskellField::Pattern)
                {
                    self.stack.push(HsWork::DeclarePattern {
                        node: pat,
                        anchor_mode: PatternAnchor::Enclosing(stmt),
                        category: BindingCategory::Generator,
                    });
                }
            } else if cflat.kind() == HaskellNodeKind::Let {
                if let NodeSlot::Present(binds) =
                    schemas::child_by_field(self.nodes, stmt, HaskellField::Binds)
                {
                    self.stack.push(HsWork::HoistDeclBlock(binds));
                    self.stack.push(HsWork::VisitChildren(binds));
                }
            } else {
                self.stack.push(HsWork::Visit(stmt));
            }
            idx = u32::from(cflat.subtree_end());
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Schedule a `ListComprehension`: qualifiers bind sequentially, then body expression.
    fn step_comprehension(&mut self, node: HsNode) {
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let NodeSlot::Present(expr) =
            schemas::child_by_field(self.nodes, node, HaskellField::Expression)
        {
            self.stack.push(HsWork::Visit(expr));
        }
        if let NodeSlot::Present(quals) =
            schemas::child_by_field(self.nodes, node, HaskellField::Qualifiers)
        {
            let qflat = schemas::require_node(self.nodes, quals);
            let qend = u32::from(qflat.subtree_end());
            let base = self.stack.len();
            let mut idx = quals.0.saturating_add(1_u32);
            while idx < qend {
                let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                    break;
                };
                let qual = HsNode(idx);
                if cflat.kind() == HaskellNodeKind::Generator {
                    if let NodeSlot::Present(expr) =
                        schemas::child_by_field(self.nodes, qual, HaskellField::Expression)
                    {
                        self.stack.push(HsWork::Visit(expr));
                    }
                    if let NodeSlot::Present(pat) =
                        schemas::child_by_field(self.nodes, qual, HaskellField::Pattern)
                    {
                        self.stack.push(HsWork::DeclarePattern {
                            node: pat,
                            anchor_mode: PatternAnchor::Enclosing(qual),
                            category: BindingCategory::Generator,
                        });
                    }
                } else if cflat.kind() == HaskellNodeKind::Let {
                    if let NodeSlot::Present(binds) =
                        schemas::child_by_field(self.nodes, qual, HaskellField::Binds)
                    {
                        self.stack.push(HsWork::HoistDeclBlock(binds));
                        self.stack.push(HsWork::VisitChildren(binds));
                    }
                } else {
                    self.stack.push(HsWork::Visit(qual));
                }
                idx = u32::from(cflat.subtree_end());
            }
            if let Some(added) = self.stack.get_mut(base..) {
                added.reverse();
            }
        }
    }

    /// Schedule a value `Bind` declaration (`name = match where binds`).
    fn step_bind(&mut self, node: HsNode) {
        let binds = schemas::child_by_field(self.nodes, node, HaskellField::Binds);
        if let NodeSlot::Present(binds_node) = binds {
            self.push_scope(node);
            self.stack.push(HsWork::PopScope);
            self.stack.push(HsWork::VisitChildren(binds_node));
            let flat = schemas::require_node(self.nodes, node);
            let fend = u32::from(flat.subtree_end());
            let base = self.stack.len();
            let mut idx = node.0.saturating_add(1_u32);
            while idx < fend {
                let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                    break;
                };
                if cflat.field() == HaskellField::Match {
                    self.stack.push(HsWork::Visit(HsNode(idx)));
                }
                idx = u32::from(cflat.subtree_end());
            }
            if let Some(added) = self.stack.get_mut(base..) {
                added.reverse();
            }
            self.stack.push(HsWork::HoistDeclBlock(binds_node));
        } else {
            let span = schemas::node_span(self.nodes, node);
            self.record_scope(node, span);
            if let NodeSlot::Present(expr) =
                schemas::child_by_field(self.nodes, node, HaskellField::Expression)
            {
                self.stack.push(HsWork::Visit(expr));
            }
            let flat = schemas::require_node(self.nodes, node);
            let fend = u32::from(flat.subtree_end());
            let base = self.stack.len();
            let mut idx = node.0.saturating_add(1_u32);
            while idx < fend {
                let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                    break;
                };
                if cflat.field() == HaskellField::Match {
                    self.stack.push(HsWork::Visit(HsNode(idx)));
                }
                idx = u32::from(cflat.subtree_end());
            }
            if let Some(added) = self.stack.get_mut(base..) {
                added.reverse();
            }
        }
    }
}

/// Build a `DeclSpec` for a Haskell lexical declaration in the current scope.
#[inline]
pub(in super::super) fn decl_spec<'a>(
    name: HsText<'a>,
    category: BindingCategory,
    decl_span: ByteSpan,
    node_span: ByteSpan,
) -> DeclSpec<'a> {
    DeclSpec {
        namespace: HS_NAMESPACE,
        name: NameText::from(name.0),
        kind: NameText::from(category),
        decl_span,
        node_span,
        placement: DeclPlacement::CurrentScope,
    }
}

/// Build a `RefSpec` for a Haskell lexical read reference.
#[inline]
pub(in super::super) fn ref_spec(
    name: HsText<'_>,
    span: ByteSpan,
    builtin: BuiltinStatus,
) -> RefSpec<'_> {
    RefSpec {
        namespace: HS_NAMESPACE,
        name: NameText::from(name.0),
        span,
        access: BindingAccess::Read,
        builtin,
    }
}
