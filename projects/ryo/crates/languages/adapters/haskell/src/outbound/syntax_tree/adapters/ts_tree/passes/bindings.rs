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
use tree_sitter::{Node as TsNode, Tree, TreeCursor};

/// Single value namespace for Haskell lexical bindings.
pub(in super::super) const HS_NAMESPACE: NamespaceId = NamespaceId(0);

/// Anchor selection for pattern-bound variables.
#[derive(Clone, Copy)]
enum PatternAnchor<'ast> {
    /// Use each bound variable node itself as its declaration anchor.
    SelfNode,
    /// Use the enclosing declaration node (`bind` or `generator`) as the anchor.
    Enclosing(TsNode<'ast>),
}

/// Pure-data Haskell walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
struct Builder<'ast, 'a> {
    /// File root node for top-down field lookup without `TsNode::parent()`.
    root: TsNode<'ast>,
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
        root,
        root_id,
        source,
        source_len,
        tables,
        prelude: PRELUDE_EXPORTS.iter().copied().collect(),
        scope_spans,
        synth_scope: 0_u32,
        actions: Vec::new(),
    };
    builder.visit_children(root);
    builder.actions
}

/// Step result while descending a `TreeCursor` from `root` to `target`.
enum DescendStep {
    /// Moved to an ancestor child containing `target`.
    Descended,
    /// Reached `target` itself; stop before pushing `target`.
    ReachedTarget,
    /// Could not descend further.
    Done,
}

/// Descend `cursor` one level toward `target` using byte-indexed child lookup.
fn descend_to_target(cursor: &mut TreeCursor<'_>, target: TsNode<'_>) -> DescendStep {
    let target_start = target.start_byte();
    let target_end = target.end_byte();
    let target_id = target.id();
    if cursor.goto_first_child_for_byte(target_start).is_none() {
        return DescendStep::Done;
    }
    loop {
        let child = cursor.node();
        if child.id() == target_id {
            return DescendStep::ReachedTarget;
        }
        let contains = if target_start < target_end {
            child.start_byte() <= target_start && child.end_byte() >= target_end
        } else {
            (child.start_byte() < target_start && child.end_byte() > target_start)
                || (child.start_byte() == target_start && child.end_byte() >= target_start)
        };
        if contains {
            return DescendStep::Descended;
        }
        if child.start_byte() > target_start || !cursor.goto_next_sibling() {
            return DescendStep::Done;
        }
    }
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
    let mut cursor = root.walk();
    loop {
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
        match descend_to_target(&mut cursor, target) {
            DescendStep::Descended => {}
            DescendStep::ReachedTarget | DescendStep::Done => break,
        }
    }
}

/// Push named AST children of `node` onto `stack` in reverse grammar order.
fn push_ast_children<'ast>(
    node: TsNode<'ast>,
    tables: &GrammarTables,
    stack: &mut Vec<TsNode<'ast>>,
) {
    let mut cursor = node.walk();
    let base = stack.len();
    for child in node.named_children(&mut cursor) {
        if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
            stack.push(child);
        }
    }
    if let Some(pushed) = stack.get_mut(base..) {
        pushed.reverse();
    }
}

/// Whether `node` has a named child sharing its exact byte span.
fn has_same_span_child(node: TsNode<'_>) -> Flag {
    let start = node.start_byte();
    let end = node.end_byte();
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.start_byte() == start && child.end_byte() == end {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Resolve the incoming grammar `FieldCode` of `target` by top-down cursor descent from `root`.
fn resolve_field_code(root: TsNode<'_>, target: TsNode<'_>, tables: &GrammarTables) -> FieldCode {
    if root.id() == target.id() {
        return FieldCode::NO_FIELD;
    }
    let mut cursor = root.walk();
    loop {
        match descend_to_target(&mut cursor, target) {
            DescendStep::Descended => {}
            DescendStep::ReachedTarget => {
                return cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                    schemas::field_code(tables, raw_id.get())
                });
            }
            DescendStep::Done => return FieldCode::NO_FIELD,
        }
    }
}

impl<'ast> Builder<'ast, '_> {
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

    /// Leave the active lexical scope.
    fn pop_scope(&mut self) {
        self.actions.push(ScopeAction::PopScope);
    }

    /// Record `node`'s owning scope when no same-span child or existing scope owns that span.
    fn record_scope(&mut self, node: TsNode<'ast>, span: ByteSpan) {
        if has_same_span_child(node) == Flag::Lowered && !self.scope_spans.contains(&span) {
            self.actions.push(ScopeAction::RecordNodeScope(span));
        }
    }

    /// Declare `name` in the current scope and register `anchor` for O(1) `semantic_edge`.
    fn declare(
        &mut self,
        name: &'ast str,
        decl_span: ByteSpan,
        anchor: TsNode<'ast>,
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
                field_code: resolve_field_code(self.root, anchor, self.tables),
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

    /// Declare all variable identifiers bound inside a pattern subtree.
    fn declare_pattern(
        &mut self,
        pattern: TsNode<'ast>,
        anchor_mode: PatternAnchor<'ast>,
        category: BindingCategory,
    ) {
        let mut stack = vec![pattern];
        while let Some(node) = stack.pop() {
            let kind = node.kind();
            if kind == "variable" {
                let name = schemas::node_text(node, self.source);
                if !name.is_empty() {
                    let span = schemas::node_span(node, self.root_id, self.source_len);
                    let anchor = match anchor_mode {
                        PatternAnchor::SelfNode => node,
                        PatternAnchor::Enclosing(enclosing) => enclosing,
                    };
                    self.declare(name, span, anchor, category);
                }
                continue;
            }
            if kind == "view_pattern" {
                let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
                let pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
                if let Some(expr) = node.child_by_field_id(expr_id) {
                    self.visit(expr);
                }
                if let Some(inner_pat) = node.child_by_field_id(pat_id) {
                    stack.push(inner_pat);
                }
                continue;
            }
            push_ast_children(node, self.tables, &mut stack);
        }
    }

    /// Hoist all mutually recursive declarations in a `declarations` or `local_binds` block.
    fn hoist_decl_block(&mut self, block: TsNode<'ast>) {
        let name_field = schemas::ts_field_id_for(self.tables, Field::Name);
        let pat_field = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let mut cursor = block.walk();
        for decl in block.named_children(&mut cursor) {
            match decl.kind() {
                "function" => {
                    if let Some(name_node) = decl.child_by_field_id(name_field) {
                        let name = schemas::node_text(name_node, self.source);
                        if !name.is_empty() {
                            let span = schemas::node_span(name_node, self.root_id, self.source_len);
                            self.declare(name, span, decl, BindingCategory::Function);
                        }
                    }
                }
                "bind" => {
                    if let Some(name_node) = decl.child_by_field_id(name_field) {
                        let name = schemas::node_text(name_node, self.source);
                        if !name.is_empty() {
                            let span = schemas::node_span(name_node, self.root_id, self.source_len);
                            self.declare(name, span, decl, BindingCategory::Variable);
                        }
                    } else if let Some(pat_node) = decl.child_by_field_id(pat_field) {
                        self.declare_pattern(
                            pat_node,
                            PatternAnchor::Enclosing(decl),
                            BindingCategory::Variable,
                        );
                    } else {
                        // Other bind shapes carry neither a direct name nor pattern.
                    }
                }
                _ => {}
            }
        }
    }

    /// Recursively visit `node` in Haskell lexical scope order.
    fn visit(&mut self, node: TsNode<'ast>) {
        match node.kind() {
            "function" => {
                self.visit_function(node);
                return;
            }
            "lambda" => {
                self.visit_lambda(node);
                return;
            }
            "alternative" => {
                self.visit_alternative(node);
                return;
            }
            "let_in" => {
                self.visit_let_in(node);
                return;
            }
            "do" | "rec" => {
                self.visit_do(node);
                return;
            }
            "list_comprehension" => {
                self.visit_comprehension(node);
                return;
            }
            "bind" => {
                self.visit_bind(node);
                return;
            }
            _ => {}
        }
        let span = schemas::node_span(node, self.root_id, self.source_len);
        self.record_scope(node, span);

        match node.kind() {
            "qualified" | "import" | "header" | "signature" | "data_type" | "newtype"
            | "type_synomym" | "type_synonym" | "fixity" | "pragma" => {}
            "variable" => self.record_read(node),
            "declarations" => {
                self.hoist_decl_block(node);
                self.visit_children(node);
            }
            _ => self.visit_children(node),
        }
    }

    /// Visit all AST child productions of `node` in grammar order.
    fn visit_children(&mut self, node: TsNode<'ast>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                self.visit(child);
            }
        }
    }

    /// Visit a `function` equation: introduce parameter scope + hoist `where` local binds.
    fn visit_function(&mut self, node: TsNode<'ast>) {
        let pats_id = schemas::ts_field_id_for(self.tables, Field::Patterns);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let match_id = schemas::ts_field_id_for(self.tables, Field::Match);
        self.push_scope(node);
        if let Some(pats) = node.child_by_field_id(pats_id) {
            self.declare_pattern(pats, PatternAnchor::SelfNode, BindingCategory::Parameter);
        }
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.hoist_decl_block(binds);
        }
        if let Some(rhs) = node.child_by_field_id(match_id) {
            self.visit(rhs);
        }
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.visit_children(binds);
        }
        self.pop_scope();
    }

    /// Visit a `lambda` expression: introduce parameter scope, then visit body expression.
    fn visit_lambda(&mut self, node: TsNode<'ast>) {
        let pats_id = schemas::ts_field_id_for(self.tables, Field::Patterns);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        self.push_scope(node);
        if let Some(pats) = node.child_by_field_id(pats_id) {
            self.declare_pattern(pats, PatternAnchor::SelfNode, BindingCategory::Parameter);
        }
        if let Some(expr) = node.child_by_field_id(expr_id) {
            self.visit(expr);
        }
        self.pop_scope();
    }

    /// Visit a `case` / `\case` alternative: introduce pattern scope + `where` local binds.
    fn visit_alternative(&mut self, node: TsNode<'ast>) {
        let single_pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let pat_list_id = schemas::ts_field_id_for(self.tables, Field::Patterns);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let match_id = schemas::ts_field_id_for(self.tables, Field::Match);
        self.push_scope(node);
        if let Some(pat) = node.child_by_field_id(single_pat_id) {
            self.declare_pattern(pat, PatternAnchor::SelfNode, BindingCategory::Parameter);
        }
        if let Some(pats) = node.child_by_field_id(pat_list_id) {
            self.declare_pattern(pats, PatternAnchor::SelfNode, BindingCategory::Parameter);
        }
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.hoist_decl_block(binds);
        }
        if let Some(rhs) = node.child_by_field_id(match_id) {
            self.visit(rhs);
        }
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.visit_children(binds);
        }
        self.pop_scope();
    }

    /// Visit a `let ... in ...` expression with mutually recursive `local_binds`.
    fn visit_let_in(&mut self, node: TsNode<'ast>) {
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        self.push_scope(node);
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.hoist_decl_block(binds);
            self.visit_children(binds);
        }
        if let Some(expr) = node.child_by_field_id(expr_id) {
            self.visit(expr);
        }
        self.pop_scope();
    }

    /// Visit a `do` or `rec` block sequentially so `x <- e` binds `x` for subsequent statements.
    fn visit_do(&mut self, node: TsNode<'ast>) {
        let pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        self.push_scope(node);
        let mut cursor = node.walk();
        for stmt in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, stmt.kind_id()) != Flag::Raised {
                continue;
            }
            match stmt.kind() {
                "bind" => {
                    if let Some(expr) = stmt.child_by_field_id(expr_id) {
                        self.visit(expr);
                    }
                    if let Some(pat) = stmt.child_by_field_id(pat_id) {
                        self.declare_pattern(
                            pat,
                            PatternAnchor::Enclosing(stmt),
                            BindingCategory::Generator,
                        );
                    }
                }
                "let" => {
                    if let Some(binds) = stmt.child_by_field_id(binds_id) {
                        self.hoist_decl_block(binds);
                        self.visit_children(binds);
                    }
                }
                _ => self.visit(stmt),
            }
        }
        self.pop_scope();
    }

    /// Visit a `list_comprehension`: qualifiers bind sequentially, then body expression.
    fn visit_comprehension(&mut self, node: TsNode<'ast>) {
        let quals_id = schemas::ts_field_id_for(self.tables, Field::Qualifiers);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        let pat_id = schemas::ts_field_id_for(self.tables, Field::Pattern);
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        self.push_scope(node);
        if let Some(quals) = node.child_by_field_id(quals_id) {
            let mut cursor = quals.walk();
            for qual in quals.named_children(&mut cursor) {
                if schemas::is_ast(self.tables, qual.kind_id()) != Flag::Raised {
                    continue;
                }
                match qual.kind() {
                    "generator" => {
                        if let Some(expr) = qual.child_by_field_id(expr_id) {
                            self.visit(expr);
                        }
                        if let Some(pat) = qual.child_by_field_id(pat_id) {
                            self.declare_pattern(
                                pat,
                                PatternAnchor::Enclosing(qual),
                                BindingCategory::Generator,
                            );
                        }
                    }
                    "let" => {
                        if let Some(binds) = qual.child_by_field_id(binds_id) {
                            self.hoist_decl_block(binds);
                            self.visit_children(binds);
                        }
                    }
                    _ => self.visit(qual),
                }
            }
        }
        if let Some(expr) = node.child_by_field_id(expr_id) {
            self.visit(expr);
        }
        self.pop_scope();
    }

    /// Visit a value `bind` declaration (`name = match where binds`).
    fn visit_bind(&mut self, node: TsNode<'ast>) {
        let binds_id = schemas::ts_field_id_for(self.tables, Field::Binds);
        let match_id = schemas::ts_field_id_for(self.tables, Field::Match);
        let expr_id = schemas::ts_field_id_for(self.tables, Field::Expression);
        if let Some(binds) = node.child_by_field_id(binds_id) {
            self.push_scope(node);
            self.hoist_decl_block(binds);
            if let Some(rhs) = node.child_by_field_id(match_id) {
                self.visit(rhs);
            }
            self.visit_children(binds);
            self.pop_scope();
        } else {
            let span = schemas::node_span(node, self.root_id, self.source_len);
            self.record_scope(node, span);
            if let Some(rhs) = node.child_by_field_id(match_id) {
                self.visit(rhs);
            }
            if let Some(expr) = node.child_by_field_id(expr_id) {
                self.visit(expr);
            }
        }
    }
}
