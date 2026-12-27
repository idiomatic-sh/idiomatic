//! Lazy per-file Elixir lexical scope and binding pass backed by `LexicalScopeServicePort`.

use super::super::constants::KERNEL_EXPORTS;
use super::super::schemas;
use super::super::types::{
    ExBindings, ExGrammarTables, ExNode, ExRootNodeId, ExScopeBuilderService, ExSourceText,
};
use super::bindings_forms::{self, ClauseFormKind};
use crate::domain::labels::types::Field;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, FieldCode, Flag, NameText, Offset};
use tree_sitter::{Node as TsNode, Tree, TreeCursor};

/// Lexical value/variable namespace for Elixir bindings.
const EX_VAR_NS: NamespaceId = NamespaceId(0);
/// Module function and alias/import/require/use namespace for Elixir bindings.
pub(super) const EX_MOD_NS: NamespaceId = NamespaceId(1);

/// Internal callback port constructing a fresh `LexicalScopeServicePort` for one Elixir file.
pub(in super::super) trait ScopeBuilderServicePort<I>:
    Clone + Send + Sync + 'static
{
    /// Concrete arena-backed lexical scope service type.
    type Scope: LexicalScopeServicePort + 'static;

    /// Construct a fresh `LexicalScopeServicePort` rooted at `root_span`.
    fn create(&self, instruments: I, root_span: ByteSpan) -> Self::Scope;
}

impl<I, F, S> ScopeBuilderServicePort<I> for ExScopeBuilderService<F, S>
where
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Scope = S;

    fn create(&self, instruments: I, root_span: ByteSpan) -> S {
        (self.0)(instruments, root_span)
    }
}

/// Category of an Elixir lexical binding declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExBindingCategory {
    /// Module-level `def`/`defp`/`defmacro`/`defmacrop`/`defguard`/`defguardp`.
    Function,
    /// Local variable bound by `=` match or pattern.
    Variable,
    /// Function, anonymous-function, or clause parameter pattern.
    Parameter,
    /// Generator binding in `with` or `for` (`pat <- expr`).
    Generator,
    /// Module alias/import/require/use binding.
    Alias,
}

impl From<ExBindingCategory> for NameText<'static> {
    fn from(category: ExBindingCategory) -> Self {
        NameText::from(match category {
            ExBindingCategory::Function => "function",
            ExBindingCategory::Variable => "variable",
            ExBindingCategory::Parameter => "parameter",
            ExBindingCategory::Generator => "generator",
            ExBindingCategory::Alias => "alias",
        })
    }
}

/// Anchor selection for pattern-bound variables.
#[derive(Clone, Copy)]
pub(super) enum ExPatternAnchor<'ast> {
    /// Use each bound identifier node itself as its declaration anchor.
    SelfNode,
    /// Use the enclosing declaration node (`binary_operator` match or generator) as the anchor.
    Enclosing(TsNode<'ast>),
}

/// One pending work item for iterative Elixir lexical-scope traversal.
pub(super) enum ExWorkStep<'ast> {
    /// Visit an AST node in Elixir lexical scope order.
    Visit(TsNode<'ast>),
    /// Declare variable identifiers bound inside an Elixir pattern node.
    Pattern {
        /// Pattern AST node.
        node: TsNode<'ast>,
        /// Anchor selection mode for bound identifiers.
        anchor_mode: ExPatternAnchor<'ast>,
        /// Binding category for bound identifiers.
        category: ExBindingCategory,
    },
    /// Push a lexical scope frame for `node`.
    EnterScope(TsNode<'ast>),
    /// Pop the innermost lexical scope frame.
    ExitScope,
}

/// Mutable Elixir walker feeding the shared `LexicalScopeServicePort`.
pub(super) struct ExScopeBuilder<'ast, 'a, S> {
    /// O(1) root node id for span clamping without `TsNode::parent()`.
    pub(super) root_id: ExRootNodeId,
    /// Source text.
    pub(super) source: ExSourceText<'ast>,
    /// Source byte length for span clamping.
    pub(super) source_len: Offset,
    /// Precomputed grammar tables.
    pub(super) tables: &'a ExGrammarTables,
    /// Shared arena-indexed lexical scope service.
    scope: S,
    /// O(1) declaration anchor span -> canonical `TsNode` table.
    anchors: FxHashMap<ByteSpan, TsNode<'ast>>,
    /// Spans already bound to a scope frame.
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
    /// Explicit heap-allocated worklist stack for iterative AST traversal.
    work: Vec<ExWorkStep<'ast>>,
    /// Parent scope ids paired with open `EnterScope` frames for debug validation.
    saved_scopes: Vec<LexicalScopeId>,
}

/// Build the Elixir lexical scope table and O(1) declaration anchors for `tree`.
pub(in super::super) fn collect_bindings<'ast, S>(
    scope: S,
    tree: &'ast Tree,
    source: ExSourceText<'ast>,
    source_len: Offset,
    tables: &ExGrammarTables,
) -> ExBindings<'ast, S>
where
    S: LexicalScopeServicePort,
{
    let root = tree.root_node();
    let root_id = ExRootNodeId(root.id());
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([schemas::node_span(root, root_id, source_len)]);
    let mut builder = ExScopeBuilder {
        root_id,
        source,
        source_len,
        tables,
        scope,
        anchors: FxHashMap::with_hasher(FxBuildHasher),
        scope_spans,
        synth_scope: 0_u32,
        work: Vec::new(),
        saved_scopes: Vec::new(),
    };
    builder.push_ast_children(root);
    builder.run();
    ExBindings {
        scope: builder.scope,
        anchors: builder.anchors,
    }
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

/// Cursor-backed top-down descent from a tree root to a target node.
struct TargetDescent<'ast> {
    /// Active tree-sitter cursor positioned on the current ancestor.
    cursor: TreeCursor<'ast>,
    /// Target node identity.
    target_id: usize,
    /// Target node inclusive start byte offset.
    target_start: usize,
    /// Target node exclusive end byte offset.
    target_end: usize,
}

impl<'ast> TargetDescent<'ast> {
    /// Start a top-down descent from `root` toward `target`.
    fn new(root: TsNode<'ast>, target: TsNode<'_>) -> Self {
        Self {
            cursor: root.walk(),
            target_id: target.id(),
            target_start: target.start_byte(),
            target_end: target.end_byte(),
        }
    }

    /// Descend one level toward `target` using byte-indexed child lookup.
    fn step(&mut self) -> DescendStep {
        let child_count = self.cursor.node().child_count();
        let Some(start_idx) = self.cursor.goto_first_child_for_byte(self.target_start) else {
            return DescendStep::Done;
        };
        for idx in start_idx..child_count {
            if idx > start_idx && !self.cursor.goto_next_sibling() {
                break;
            }
            let child = self.cursor.node();
            if child.id() == self.target_id {
                return DescendStep::ReachedTarget;
            }
            let contains = if self.target_start < self.target_end {
                child.start_byte() <= self.target_start && child.end_byte() >= self.target_end
            } else {
                (child.start_byte() < self.target_start && child.end_byte() > self.target_start)
                    || (child.start_byte() == self.target_start
                        && child.end_byte() >= self.target_start)
            };
            if contains {
                return DescendStep::Descended;
            }
            if child.start_byte() > self.target_start {
                return DescendStep::Done;
            }
        }
        DescendStep::Done
    }
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors<'ast>(
    root: TsNode<'ast>,
    target: TsNode<'ast>,
    tables: &ExGrammarTables,
    ancestors: &mut Vec<ExNode<'ast>>,
) {
    if root.id() == target.id() {
        return;
    }
    let root_id = root.id();
    let mut descent = TargetDescent::new(root, target);
    loop {
        let current = descent.cursor.node();
        if tables.is_ast(current.kind_id()) == Flag::Raised {
            let field_code = descent
                .cursor
                .field_id()
                .map_or(FieldCode::NO_FIELD, |raw_id| {
                    tables.field_code(raw_id.get())
                });
            let edges = if current.id() == root_id {
                SiblingEdges::Neither
            } else {
                SiblingEdges::Both
            };
            ancestors.push(ExNode {
                raw: current,
                field_code,
                edges,
            });
        }
        match descent.step() {
            DescendStep::Descended => {}
            DescendStep::ReachedTarget | DescendStep::Done => break,
        }
    }
}

/// Resolve the incoming grammar `FieldCode` of `target` by top-down cursor descent from `root`.
pub(in super::super) fn resolve_field_code(
    root: TsNode<'_>,
    target: TsNode<'_>,
    tables: &ExGrammarTables,
) -> FieldCode {
    if root.id() == target.id() {
        return FieldCode::NO_FIELD;
    }
    let mut descent = TargetDescent::new(root, target);
    loop {
        match descent.step() {
            DescendStep::Descended => {}
            DescendStep::ReachedTarget => {
                return descent
                    .cursor
                    .field_id()
                    .map_or(FieldCode::NO_FIELD, |raw_id| {
                        tables.field_code(raw_id.get())
                    });
            }
            DescendStep::Done => return FieldCode::NO_FIELD,
        }
    }
}

impl<'ast, S> ExScopeBuilder<'ast, '_, S>
where
    S: LexicalScopeServicePort,
{
    /// Drain the explicit worklist stack in Elixir lexical scope order.
    fn run(&mut self) {
        while let Some(step) = self.work.pop() {
            match step {
                ExWorkStep::EnterScope(node) => self.enter_scope(node),
                ExWorkStep::ExitScope => self.exit_scope(),
                ExWorkStep::Pattern {
                    node,
                    anchor_mode,
                    category,
                } => self.step_pattern(node, anchor_mode, category),
                ExWorkStep::Visit(node) => self.step_visit(node),
            }
        }
    }

    /// Current length of the worklist stack for forward-enqueue + reverse batching.
    pub(super) const fn work_len(&self) -> usize {
        self.work.len()
    }

    /// Push one pending work item onto the worklist stack.
    pub(super) fn push_step(&mut self, step: ExWorkStep<'ast>) {
        self.work.push(step);
    }

    /// Reverse items pushed since `base` so forward-enqueued steps pop in execution order.
    pub(super) fn reverse_work_from(&mut self, base: usize) {
        if let Some(pushed) = self.work.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push a lexical scope frame for `node` and record its parent scope for restoration checks.
    pub(super) fn enter_scope(&mut self, node: TsNode<'ast>) {
        let saved = self.scope.current_scope();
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
        let pushed = self.scope.push_scope(scope_span);
        debug_assert!(pushed != saved, "pushed scope must differ from parent");
        self.saved_scopes.push(saved);
    }

    /// Pop the active lexical scope frame and verify it restores the recorded parent scope.
    fn exit_scope(&mut self) {
        let restored = self.scope.pop_scope();
        if let Some(saved) = self.saved_scopes.pop() {
            debug_assert!(restored == saved, "popped scope must restore parent");
        }
    }

    /// Declare `name` in `namespace` at the current scope and register `anchor` for O(1) `semantic_edge`.
    pub(super) fn declare(
        &mut self,
        namespace: NamespaceId,
        name: &str,
        decl_span: ByteSpan,
        anchor: TsNode<'ast>,
        category: ExBindingCategory,
    ) {
        let node_span = schemas::node_span(anchor, self.root_id, self.source_len);
        match self.scope.declare(DeclSpec {
            namespace,
            name: NameText::from(name),
            kind: NameText::from(category),
            decl_span,
            node_span,
            placement: DeclPlacement::CurrentScope,
        }) {
            DeclOutcome::Primary(_) => {
                self.anchors.extend([(node_span, anchor)]);
            }
            DeclOutcome::Redeclared(_) => {}
        }
    }

    /// Record a variable read occurrence at `node`.
    fn record_read(&mut self, node: TsNode<'ast>) {
        let span = schemas::node_span(node, self.root_id, self.source_len);
        let name = schemas::node_text(node, self.source);
        if name == "_" {
            return;
        }
        let builtin = if KERNEL_EXPORTS.binary_search(&name).is_ok() {
            BuiltinStatus::Builtin
        } else {
            BuiltinStatus::User
        };
        match self.scope.record_ref(RefSpec {
            namespace: EX_VAR_NS,
            name: NameText::from(name),
            span,
            access: BindingAccess::Read,
            builtin,
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    }

    /// Process one pattern node and enqueue its sub-patterns or pinned expressions onto `self.work`.
    fn step_pattern(
        &mut self,
        node: TsNode<'ast>,
        anchor_mode: ExPatternAnchor<'ast>,
        category: ExBindingCategory,
    ) {
        let op_id = self.tables.ts_field_id_for(Field::Operator);
        let operand_id = self.tables.ts_field_id_for(Field::Operand);
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        let val_id = self.tables.ts_field_id_for(Field::Value);

        match node.kind() {
            "identifier" => {
                let name = schemas::node_text(node, self.source);
                if !name.is_empty() && name != "_" {
                    let span = schemas::node_span(node, self.root_id, self.source_len);
                    let anchor = match anchor_mode {
                        ExPatternAnchor::SelfNode => node,
                        ExPatternAnchor::Enclosing(enclosing) => enclosing,
                    };
                    self.declare(EX_VAR_NS, name, span, anchor, category);
                }
            }
            "unary_operator" => {
                let op = node
                    .child_by_field_id(op_id)
                    .map(|tok| schemas::node_text(tok, self.source));
                if op == Some("^") {
                    if let Some(operand) = node.child_by_field_id(operand_id) {
                        self.work.push(ExWorkStep::Visit(operand));
                    }
                } else if op == Some("@") {
                    // Module attribute constant inside pattern is a compile-time literal.
                } else if let Some(operand) = node.child_by_field_id(operand_id) {
                    self.work.push(ExWorkStep::Pattern {
                        node: operand,
                        anchor_mode,
                        category,
                    });
                } else {
                    // Other unary forms without operand.
                }
            }
            "binary_operator" => {
                let op = node
                    .child_by_field_id(op_id)
                    .map(|tok| schemas::node_text(tok, self.source));
                if op == Some("\\\\") {
                    if let Some(left) = node.child_by_field_id(left_id) {
                        self.work.push(ExWorkStep::Pattern {
                            node: left,
                            anchor_mode,
                            category,
                        });
                    }
                    if let Some(right) = node.child_by_field_id(right_id) {
                        self.work.push(ExWorkStep::Visit(right));
                    }
                } else if matches!(op, Some("::" | "in")) {
                    if let Some(left) = node.child_by_field_id(left_id) {
                        self.work.push(ExWorkStep::Pattern {
                            node: left,
                            anchor_mode,
                            category,
                        });
                    }
                } else {
                    if let Some(right) = node.child_by_field_id(right_id) {
                        self.work.push(ExWorkStep::Pattern {
                            node: right,
                            anchor_mode,
                            category,
                        });
                    }
                    if let Some(left) = node.child_by_field_id(left_id) {
                        self.work.push(ExWorkStep::Pattern {
                            node: left,
                            anchor_mode,
                            category,
                        });
                    }
                }
            }
            "pair" => {
                if let Some(val) = node.child_by_field_id(val_id) {
                    self.work.push(ExWorkStep::Pattern {
                        node: val,
                        anchor_mode,
                        category,
                    });
                }
            }
            "struct" | "alias" | "atom" | "integer" | "float" | "char" | "boolean" | "nil"
            | "string" | "charlist" | "sigil" | "dot" | "call" => {}
            _ => {
                self.push_pattern_children(node, anchor_mode, category);
            }
        }
    }

    /// Push named AST children of `node` as `ExWorkStep::Pattern` items in reverse grammar order.
    fn push_pattern_children(
        &mut self,
        node: TsNode<'ast>,
        anchor_mode: ExPatternAnchor<'ast>,
        category: ExBindingCategory,
    ) {
        let base = self.work.len();
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                self.work.push(ExWorkStep::Pattern {
                    node: child,
                    anchor_mode,
                    category,
                });
            }
        }
        self.reverse_work_from(base);
    }

    /// Process one AST node in Elixir lexical scope order and enqueue child work onto `self.work`.
    fn step_visit(&mut self, node: TsNode<'ast>) {
        match node.kind() {
            "call" => {
                self.step_call(node);
                return;
            }
            "anonymous_function" => {
                self.step_anonymous_function(node);
                return;
            }
            "binary_operator" if self.step_binary_operator(node) == Flag::Raised => {
                return;
            }
            "dot" => {
                self.push_dot_children(node);
                return;
            }
            "identifier" => {
                self.record_read(node);
                return;
            }
            "alias" => {
                let span = schemas::node_span(node, self.root_id, self.source_len);
                let name = schemas::node_text(node, self.source);
                let first = name.split('.').next().unwrap_or(name).trim();
                match self.scope.record_ref(RefSpec {
                    namespace: EX_MOD_NS,
                    name: NameText::from(first),
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::User,
                }) {
                    SymbolResolution::Symbol(_)
                    | SymbolResolution::Builtin
                    | SymbolResolution::Unbound => {}
                }
                return;
            }
            "integer"
            | "float"
            | "char"
            | "boolean"
            | "nil"
            | "atom"
            | "keyword"
            | "quoted_content"
            | "escape_sequence"
            | "sigil_name"
            | "sigil_modifiers"
            | "operator_identifier" => return,
            _ => {}
        }
        self.push_ast_children(node);
    }

    /// Push concrete AST children of a `dot` node in reverse order, skipping member-name `right`.
    fn push_dot_children(&mut self, node: TsNode<'ast>) {
        let right_id = self.tables.ts_field_id_for(Field::Right);
        let dot_right = node.child_by_field_id(right_id);
        let base = self.work.len();
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised
                && !(child.kind() == "identifier"
                    && dot_right.is_some_and(|right| right.id() == child.id()))
            {
                self.work.push(ExWorkStep::Visit(child));
            }
        }
        self.reverse_work_from(base);
    }

    /// Push all concrete AST children of `node` onto `self.work` in reverse grammar order.
    pub(super) fn push_ast_children(&mut self, node: TsNode<'ast>) {
        let base = self.work.len();
        self.enqueue_ast_children_forward(node);
        self.reverse_work_from(base);
    }

    /// Append concrete AST children of `node` onto `self.work` in forward grammar order.
    pub(super) fn enqueue_ast_children_forward(&mut self, node: TsNode<'ast>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                self.work.push(ExWorkStep::Visit(child));
            }
        }
    }

    /// Handle `=` match expressions: evaluate RHS first, then declare LHS pattern bindings.
    fn step_binary_operator(&mut self, node: TsNode<'ast>) -> Flag {
        let op_id = self.tables.ts_field_id_for(Field::Operator);
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        let Some(op_node) = node.child_by_field_id(op_id) else {
            return Flag::Lowered;
        };
        if schemas::node_text(op_node, self.source) != "=" {
            return Flag::Lowered;
        }
        if let Some(left) = node.child_by_field_id(left_id) {
            self.work.push(ExWorkStep::Pattern {
                node: left,
                anchor_mode: ExPatternAnchor::Enclosing(node),
                category: ExBindingCategory::Variable,
            });
        }
        if let Some(right) = node.child_by_field_id(right_id) {
            self.work.push(ExWorkStep::Visit(right));
        }
        Flag::Raised
    }

    /// Enqueue an `anonymous_function` (`fn ... end`), giving each `stab_clause` its own scope.
    fn step_anonymous_function(&mut self, node: TsNode<'ast>) {
        let base = self.work.len();
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "stab_clause" {
                self.enqueue_pattern_stab_clause_forward(child, ExBindingCategory::Parameter);
            } else if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                self.work.push(ExWorkStep::Visit(child));
            } else {
                // Non-AST token child.
            }
        }
        self.reverse_work_from(base);
    }

    /// Append a pattern-binding `stab_clause` (`pat [when guard] -> body`) in forward execution order.
    pub(super) fn enqueue_pattern_stab_clause_forward(
        &mut self,
        clause: TsNode<'ast>,
        category: ExBindingCategory,
    ) {
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        let op_id = self.tables.ts_field_id_for(Field::Operator);
        self.work.push(ExWorkStep::EnterScope(clause));
        if let Some(left) = clause.child_by_field_id(left_id) {
            if left.kind() == "binary_operator"
                && left
                    .child_by_field_id(op_id)
                    .is_some_and(|op| schemas::node_text(op, self.source) == "when")
            {
                if let Some(pat) = left.child_by_field_id(left_id) {
                    self.work.push(ExWorkStep::Pattern {
                        node: pat,
                        anchor_mode: ExPatternAnchor::SelfNode,
                        category,
                    });
                }
                if let Some(guard) = left.child_by_field_id(right_id) {
                    self.work.push(ExWorkStep::Visit(guard));
                }
            } else {
                self.work.push(ExWorkStep::Pattern {
                    node: left,
                    anchor_mode: ExPatternAnchor::SelfNode,
                    category,
                });
            }
        }
        if let Some(right) = clause.child_by_field_id(right_id) {
            self.work.push(ExWorkStep::Visit(right));
        }
        self.work.push(ExWorkStep::ExitScope);
    }

    /// Append a `cond` `stab_clause` (where `left` is an expression) in forward execution order.
    pub(super) fn enqueue_cond_stab_clause_forward(&mut self, clause: TsNode<'ast>) {
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        self.work.push(ExWorkStep::EnterScope(clause));
        if let Some(left) = clause.child_by_field_id(left_id) {
            self.work.push(ExWorkStep::Visit(left));
        }
        if let Some(right) = clause.child_by_field_id(right_id) {
            self.work.push(ExWorkStep::Visit(right));
        }
        self.work.push(ExWorkStep::ExitScope);
    }

    /// Enqueue an Elixir `call` expression, delegating special forms to `bindings_forms`.
    fn step_call(&mut self, node: TsNode<'ast>) {
        let target_id = self.tables.ts_field_id_for(Field::Target);
        let Some(target) = node.child_by_field_id(target_id) else {
            self.push_ast_children(node);
            return;
        };
        if target.kind() != "identifier" {
            self.push_ast_children(node);
            return;
        }
        let callee = schemas::node_text(target, self.source);
        match callee {
            "defmodule" | "defprotocol" | "defimpl" => bindings_forms::visit_module_def(self, node),
            "def" | "defp" | "defmacro" | "defmacrop" | "defguard" | "defguardp" => {
                bindings_forms::visit_function_def(self, node);
            }
            "alias" | "import" | "require" | "use" => {
                bindings_forms::visit_directive_call(self, node);
            }
            "case" | "receive" | "try" => {
                bindings_forms::visit_clause_form(self, node, ClauseFormKind::Pattern);
            }
            "cond" => bindings_forms::visit_clause_form(self, node, ClauseFormKind::Cond),
            "if" | "unless" => bindings_forms::visit_branch_form(self, node),
            "with" | "for" => bindings_forms::visit_generator_form(self, node),
            _ => {
                self.push_ast_children(node);
            }
        }
    }
}
