//! Lazy per-file Haskell lexical scope and binding pass producing pure `ScopeAction`s.

use super::super::constants::PRELUDE_EXPORTS;
use super::super::schemas;
use super::super::types::{
    BindingCategory, GrammarTables, HsNode, RootNodeId, ScopeAction, SourceText,
};
use crate::domain::labels::types::Field;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::schema::{BuiltinStatus, NamespaceId};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use tree_sitter::{Node as TsNode, Tree};

/// Single value namespace for Haskell lexical bindings.
pub(in super::super) const HS_NAMESPACE: NamespaceId = NamespaceId(0);

/// Anchor selection for pattern-bound variables.
#[derive(Clone, Copy)]
enum PatternAnchor<'ast> {
    /// Use each bound variable node itself as its declaration anchor.
    SelfNode,
    /// Use the enclosing declaration node (`bind` or `generator`) and its field code as the anchor.
    Enclosing(TsNode<'ast>, FieldCode),
}

/// Explicit heap worklist item replacing mutual recursion in Haskell binding collection.
enum HsWork<'ast> {
    /// Visit one Haskell syntax node in lexical scope order.
    Visit(TsNode<'ast>),
    /// Schedule all AST child productions of a node in grammar order.
    VisitChildren(TsNode<'ast>),
    /// Declare variable identifiers inside a pattern node (and visit any `view_pattern` expr).
    DeclarePattern {
        /// Current pattern node.
        node: TsNode<'ast>,
        /// Incoming grammar field role of `node`.
        field_code: FieldCode,
        /// Declaration anchor selection mode.
        anchor_mode: PatternAnchor<'ast>,
        /// Binding category applied to declared identifiers.
        category: BindingCategory,
    },
    /// Schedule hoisting of all declarations inside a `declarations` or `local_binds` block.
    HoistDeclBlock(TsNode<'ast>),
    /// Hoist one `function` or `bind` declaration inside a declaration block.
    HoistDecl(TsNode<'ast>, FieldCode),
    /// Leave the active lexical scope.
    PopScope,
}

/// Pure-data Haskell walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
struct Builder<'ast, 'a> {
    /// O(1) root node id for span clamping without `TsNode::parent()`.
    root_id: RootNodeId,
    /// Source text.
    source: SourceText<'ast>,
    /// Source byte length for span clamping.
    source_len: Offset,
    /// Precomputed grammar tables.
    tables: &'a GrammarTables,
    /// Prelude export names for builtin classification.
    prelude: FxHashSet<&'static str>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
    /// Explicit LIFO traversal worklist.
    stack: Vec<HsWork<'ast>>,
    /// Ordered pure-data scope and binding actions.
    actions: Vec<ScopeAction<'ast>>,
}

/// Collect ordered Haskell lexical scope and binding actions for `tree`.
pub(in super::super) fn collect_binding_actions<'ast>(
    tree: &'ast Tree,
    source: SourceText<'ast>,
    source_len: Offset,
    tables: &GrammarTables,
) -> Vec<ScopeAction<'ast>> {
    let root = tree.root_node();
    let root_id = RootNodeId(root.id());
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([schemas::node_span(root, root_id, source_len)]);
    let mut builder = Builder {
        root_id,
        source,
        source_len,
        tables,
        prelude: PRELUDE_EXPORTS.iter().copied().collect(),
        scope_spans,
        synth_scope: 0_u32,
        stack: Vec::with_capacity(64_usize),
        actions: Vec::with_capacity(64_usize),
    };
    builder.push_visit_children(root);
    while let Some(work) = builder.stack.pop() {
        match work {
            HsWork::Visit(node) => match node.kind() {
                "function" => builder.step_function(node),
                "lambda" => builder.step_lambda(node),
                "alternative" => builder.step_alternative(node),
                "let_in" => builder.step_let_in(node),
                "do" | "rec" => builder.step_do(node),
                "list_comprehension" => builder.step_comprehension(node),
                "bind" => builder.step_bind(node),
                _ => builder.step_visit_other(node),
            },
            HsWork::VisitChildren(node) => builder.push_visit_children(node),
            HsWork::DeclarePattern {
                node,
                field_code,
                anchor_mode,
                category,
            } => builder.step_declare_pattern(node, field_code, anchor_mode, category),
            HsWork::HoistDeclBlock(block) => builder.push_hoist_decl_block(block),
            HsWork::HoistDecl(decl, field_code) => builder.step_hoist_decl(decl, field_code),
            HsWork::PopScope => builder.actions.push(ScopeAction::PopScope),
        }
    }
    builder.actions
}

/// State of the single-loop top-down cursor descent in `push_ancestors`.
enum DescentState {
    /// Record the current ancestor node and descend to its first candidate child.
    VisitAncestor,
    /// Scan siblings at the current level to locate the child containing `target`.
    ScanSiblings,
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors<'ast>(
    root: TsNode<'ast>,
    target: TsNode<'ast>,
    tables: &GrammarTables,
    ancestors: &mut Vec<HsNode<'ast>>,
) {
    if root.id() == target.id() {
        return;
    }
    let root_id = root.id();
    let target_start = target.start_byte();
    let target_end = target.end_byte();
    let target_id = target.id();
    let mut cursor = root.walk();
    let mut state = DescentState::VisitAncestor;
    loop {
        match state {
            DescentState::VisitAncestor => {
                let current = cursor.node();
                if schemas::is_ast(tables, current.kind_id()) == Flag::Raised {
                    let field_code = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        schemas::field_code(tables, raw_id.get())
                    });
                    let edges = if current.id() == root_id {
                        SiblingEdges::Neither
                    } else {
                        SiblingEdges::Both
                    };
                    ancestors.push(HsNode {
                        raw: current,
                        field_code,
                        edges,
                    });
                }
                if cursor.goto_first_child_for_byte(target_start).is_none() {
                    break;
                }
                state = DescentState::ScanSiblings;
            }
            DescentState::ScanSiblings => {
                let child = cursor.node();
                if child.id() == target_id {
                    break;
                }
                let contains = if target_start < target_end {
                    child.start_byte() <= target_start && child.end_byte() >= target_end
                } else {
                    (child.start_byte() < target_start && child.end_byte() > target_start)
                        || (child.start_byte() == target_start && child.end_byte() >= target_start)
                };
                if contains {
                    state = DescentState::VisitAncestor;
                } else if child.start_byte() > target_start || !cursor.goto_next_sibling() {
                    break;
                } else {
                    // Stay in `ScanSiblings` at the next sibling.
                }
            }
        }
    }
}

impl<'ast> Builder<'ast, '_> {
    /// Push `HsWork::Visit` for AST child productions of `node` in grammar-order pop sequence.
    fn push_visit_children(&mut self, node: TsNode<'ast>) {
        let mut cursor = node.walk();
        let base = self.stack.len();
        for child in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                self.stack.push(HsWork::Visit(child));
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push `HsWork::DeclarePattern` for AST child productions of `node` in grammar-order pop sequence.
    fn push_pattern_children(
        &mut self,
        node: TsNode<'ast>,
        anchor_mode: PatternAnchor<'ast>,
        category: BindingCategory,
    ) {
        let mut cursor = node.walk();
        let base = self.stack.len();
        if cursor.goto_first_child() {
            for _ in 0_usize..node.child_count() {
                let child = cursor.node();
                if child.is_named() && schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                {
                    let field_code = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        schemas::field_code(self.tables, raw_id.get())
                    });
                    self.stack.push(HsWork::DeclarePattern {
                        node: child,
                        field_code,
                        anchor_mode,
                        category,
                    });
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push `HsWork::HoistDecl` for direct `function` and `bind` children of `block` in grammar order.
    fn push_hoist_decl_block(&mut self, block: TsNode<'ast>) {
        let mut cursor = block.walk();
        let base = self.stack.len();
        if cursor.goto_first_child() {
            for _ in 0_usize..block.child_count() {
                let decl = cursor.node();
                if decl.is_named() && matches!(decl.kind(), "function" | "bind") {
                    let field_code = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        schemas::field_code(self.tables, raw_id.get())
                    });
                    self.stack.push(HsWork::HoistDecl(decl, field_code));
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push a lexical scope for `node`.
    fn push_scope(&mut self, node: TsNode<'ast>) {
        let raw_span = schemas::node_span(node, self.root_id, self.source_len);
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = self.synth_scope.saturating_add(1_u32);
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope)),
                end: Offset::from(u32::MAX),
            }
        };
        self.actions.push(ScopeAction::PushScope(scope_span));
    }

    /// Record `node`'s owning scope when no same-span child or existing scope owns that span.
    fn record_scope(&mut self, node: TsNode<'ast>, span: ByteSpan) {
        if self.scope_spans.contains(&span) {
            return;
        }
        let start = node.start_byte();
        let end = node.end_byte();
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.start_byte() == start && child.end_byte() == end {
                return;
            }
        }
        self.actions.push(ScopeAction::RecordNodeScope(span));
    }

    /// Declare `name` in the current scope and register `anchor` for O(1) `semantic_edge`.
    fn declare(
        &mut self,
        name: &'ast str,
        decl_span: ByteSpan,
        anchor: TsNode<'ast>,
        field_code: FieldCode,
        category: BindingCategory,
    ) {
        let node_span = schemas::node_span(anchor, self.root_id, self.source_len);
        let edges = if anchor.id() == self.root_id.0 {
            SiblingEdges::Neither
        } else {
            SiblingEdges::Both
        };
        self.actions.push(ScopeAction::Declare {
            name,
            category,
            decl_span,
            node_span,
            anchor: HsNode {
                raw: anchor,
                field_code,
                edges,
            },
        });
    }

    /// Record a variable read occurrence at `node` when not already a declaration anchor.
    fn record_read(&mut self, node: TsNode<'ast>) {
        let span = schemas::node_span(node, self.root_id, self.source_len);
        let name = schemas::node_text(node, self.source);
        let builtin = if self.prelude.contains(name) {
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
        node: TsNode<'ast>,
        field_code: FieldCode,
        anchor_mode: PatternAnchor<'ast>,
        category: BindingCategory,
    ) {
        let kind = node.kind();
        if kind == "variable" {
            let name = schemas::node_text(node, self.source);
            if !name.is_empty() {
                let span = schemas::node_span(node, self.root_id, self.source_len);
                let (anchor, anchor_field) = match anchor_mode {
                    PatternAnchor::SelfNode => (node, field_code),
                    PatternAnchor::Enclosing(enclosing, enclosing_field) => {
                        (enclosing, enclosing_field)
                    }
                };
                self.declare(name, span, anchor, anchor_field, category);
            }
            return;
        }
        if kind == "view_pattern" {
            let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
            let pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
            if let Some(inner_pat) = node.child_by_field_id(pat_id) {
                self.stack.push(HsWork::DeclarePattern {
                    node: inner_pat,
                    field_code: FieldCode::from(Field::Pattern),
                    anchor_mode,
                    category,
                });
            }
            if let Some(expr) = node.child_by_field_id(expr_id) {
                self.stack.push(HsWork::Visit(expr));
            }
            return;
        }
        self.push_pattern_children(node, anchor_mode, category);
    }

    /// Hoist one `function` or `bind` declaration inside a `declarations` or `local_binds` block.
    fn step_hoist_decl(&mut self, decl: TsNode<'ast>, field_code: FieldCode) {
        let name_field = schemas::ts_field_id_for(self.tables, Field::Name);
        let pat_field = schemas::ts_field_id_for(self.tables, Field::Pattern);
        match decl.kind() {
            "function" => {
                if let Some(name_node) = decl.child_by_field_id(name_field) {
                    let name = schemas::node_text(name_node, self.source);
                    if !name.is_empty() {
                        let span = schemas::node_span(name_node, self.root_id, self.source_len);
                        self.declare(name, span, decl, field_code, BindingCategory::Function);
                    }
                }
            }
            "bind" => {
                if let Some(name_node) = decl.child_by_field_id(name_field) {
                    let name = schemas::node_text(name_node, self.source);
                    if !name.is_empty() {
                        let span = schemas::node_span(name_node, self.root_id, self.source_len);
                        self.declare(name, span, decl, field_code, BindingCategory::Variable);
                    }
                } else if let Some(pat_node) = decl.child_by_field_id(pat_field) {
                    self.stack.push(HsWork::DeclarePattern {
                        node: pat_node,
                        field_code: FieldCode::from(Field::Pattern),
                        anchor_mode: PatternAnchor::Enclosing(decl, field_code),
                        category: BindingCategory::Variable,
                    });
                } else {
                    // Other bind shapes carry neither a direct name nor pattern.
                }
            }
            _ => {}
        }
    }

    /// Visit a non-scope-introducing Haskell syntax node in lexical scope order.
    fn step_visit_other(&mut self, node: TsNode<'ast>) {
        let span = schemas::node_span(node, self.root_id, self.source_len);
        self.record_scope(node, span);

        match node.kind() {
            "qualified" | "import" | "header" | "signature" | "data_type" | "newtype"
            | "type_synomym" | "type_synonym" | "fixity" | "pragma" => {}
            "variable" => self.record_read(node),
            "declarations" => {
                self.stack.push(HsWork::VisitChildren(node));
                self.stack.push(HsWork::HoistDeclBlock(node));
            }
            _ => self.push_visit_children(node),
        }
    }

    /// Schedule a `function` equation: introduce parameter scope + hoist `where` local binds.
    fn step_function(&mut self, node: TsNode<'ast>) {
        let pats_id = schemas::ts_field_id_for(self.tables, Field::Patterns);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let match_id = schemas::ts_field_id_for(self.tables, Field::Match);
        let binds = node.child_by_field_id(binds_id);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let Some(binds_node) = binds {
            self.stack.push(HsWork::VisitChildren(binds_node));
        }
        if let Some(rhs) = node.child_by_field_id(match_id) {
            self.stack.push(HsWork::Visit(rhs));
        }
        if let Some(binds_node) = binds {
            self.stack.push(HsWork::HoistDeclBlock(binds_node));
        }
        if let Some(pats) = node.child_by_field_id(pats_id) {
            self.stack.push(HsWork::DeclarePattern {
                node: pats,
                field_code: FieldCode::from(Field::Patterns),
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
    }

    /// Schedule a `lambda` expression: introduce parameter scope, then visit body expression.
    fn step_lambda(&mut self, node: TsNode<'ast>) {
        let pats_id = schemas::ts_field_id_for(self.tables, Field::Patterns);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let Some(expr) = node.child_by_field_id(expr_id) {
            self.stack.push(HsWork::Visit(expr));
        }
        if let Some(pats) = node.child_by_field_id(pats_id) {
            self.stack.push(HsWork::DeclarePattern {
                node: pats,
                field_code: FieldCode::from(Field::Patterns),
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
    }

    /// Schedule a `case` / `\case` alternative: introduce pattern scope + `where` local binds.
    fn step_alternative(&mut self, node: TsNode<'ast>) {
        let single_pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let pat_list_id = schemas::ts_field_id_for(self.tables, Field::Patterns);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let match_id = schemas::ts_field_id_for(self.tables, Field::Match);
        let binds = node.child_by_field_id(binds_id);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let Some(binds_node) = binds {
            self.stack.push(HsWork::VisitChildren(binds_node));
        }
        if let Some(rhs) = node.child_by_field_id(match_id) {
            self.stack.push(HsWork::Visit(rhs));
        }
        if let Some(binds_node) = binds {
            self.stack.push(HsWork::HoistDeclBlock(binds_node));
        }
        if let Some(pats) = node.child_by_field_id(pat_list_id) {
            self.stack.push(HsWork::DeclarePattern {
                node: pats,
                field_code: FieldCode::from(Field::Patterns),
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
        if let Some(pat) = node.child_by_field_id(single_pat_id) {
            self.stack.push(HsWork::DeclarePattern {
                node: pat,
                field_code: FieldCode::from(Field::Pattern),
                anchor_mode: PatternAnchor::SelfNode,
                category: BindingCategory::Parameter,
            });
        }
    }

    /// Schedule a `let ... in ...` expression with mutually recursive `local_binds`.
    fn step_let_in(&mut self, node: TsNode<'ast>) {
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let Some(expr) = node.child_by_field_id(expr_id) {
            self.stack.push(HsWork::Visit(expr));
        }
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.stack.push(HsWork::VisitChildren(binds));
            self.stack.push(HsWork::HoistDeclBlock(binds));
        }
    }

    /// Schedule a `do` or `rec` block sequentially so `x <- e` binds `x` for subsequent statements.
    fn step_do(&mut self, node: TsNode<'ast>) {
        let pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        let base = self.stack.len();
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            for _ in 0_usize..node.child_count() {
                let stmt = cursor.node();
                if stmt.is_named() && schemas::is_ast(self.tables, stmt.kind_id()) == Flag::Raised {
                    match stmt.kind() {
                        "bind" => {
                            let stmt_field =
                                cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                                    schemas::field_code(self.tables, raw_id.get())
                                });
                            if let Some(expr) = stmt.child_by_field_id(expr_id) {
                                self.stack.push(HsWork::Visit(expr));
                            }
                            if let Some(pat) = stmt.child_by_field_id(pat_id) {
                                self.stack.push(HsWork::DeclarePattern {
                                    node: pat,
                                    field_code: FieldCode::from(Field::Pattern),
                                    anchor_mode: PatternAnchor::Enclosing(stmt, stmt_field),
                                    category: BindingCategory::Generator,
                                });
                            }
                        }
                        "let" => {
                            if let Some(binds) = stmt.child_by_field_id(binds_id) {
                                self.stack.push(HsWork::HoistDeclBlock(binds));
                                self.stack.push(HsWork::VisitChildren(binds));
                            }
                        }
                        _ => self.stack.push(HsWork::Visit(stmt)),
                    }
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Schedule a `list_comprehension`: qualifiers bind sequentially, then body expression.
    fn step_comprehension(&mut self, node: TsNode<'ast>) {
        let quals_id = schemas::ts_field_id_for(self.tables, Field::Qualifiers);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        let pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        self.push_scope(node);
        self.stack.push(HsWork::PopScope);
        if let Some(expr) = node.child_by_field_id(expr_id) {
            self.stack.push(HsWork::Visit(expr));
        }
        if let Some(quals) = node.child_by_field_id(quals_id) {
            let base = self.stack.len();
            let mut cursor = quals.walk();
            if cursor.goto_first_child() {
                for _ in 0_usize..quals.child_count() {
                    let qual = cursor.node();
                    if qual.is_named()
                        && schemas::is_ast(self.tables, qual.kind_id()) == Flag::Raised
                    {
                        match qual.kind() {
                            "generator" => {
                                let qual_field =
                                    cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                                        schemas::field_code(self.tables, raw_id.get())
                                    });
                                if let Some(expr) = qual.child_by_field_id(expr_id) {
                                    self.stack.push(HsWork::Visit(expr));
                                }
                                if let Some(pat) = qual.child_by_field_id(pat_id) {
                                    self.stack.push(HsWork::DeclarePattern {
                                        node: pat,
                                        field_code: FieldCode::from(Field::Pattern),
                                        anchor_mode: PatternAnchor::Enclosing(qual, qual_field),
                                        category: BindingCategory::Generator,
                                    });
                                }
                            }
                            "let" => {
                                if let Some(binds) = qual.child_by_field_id(binds_id) {
                                    self.stack.push(HsWork::HoistDeclBlock(binds));
                                    self.stack.push(HsWork::VisitChildren(binds));
                                }
                            }
                            _ => self.stack.push(HsWork::Visit(qual)),
                        }
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
            if let Some(added) = self.stack.get_mut(base..) {
                added.reverse();
            }
        }
    }

    /// Schedule a value `bind` declaration (`name = match where binds`).
    fn step_bind(&mut self, node: TsNode<'ast>) {
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let match_id = schemas::ts_field_id_for(self.tables, Field::Match);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.push_scope(node);
            self.stack.push(HsWork::PopScope);
            self.stack.push(HsWork::VisitChildren(binds));
            if let Some(rhs) = node.child_by_field_id(match_id) {
                self.stack.push(HsWork::Visit(rhs));
            }
            self.stack.push(HsWork::HoistDeclBlock(binds));
        } else {
            let span = schemas::node_span(node, self.root_id, self.source_len);
            self.record_scope(node, span);
            if let Some(expr) = node.child_by_field_id(expr_id) {
                self.stack.push(HsWork::Visit(expr));
            }
            if let Some(rhs) = node.child_by_field_id(match_id) {
                self.stack.push(HsWork::Visit(rhs));
            }
        }
    }
}
