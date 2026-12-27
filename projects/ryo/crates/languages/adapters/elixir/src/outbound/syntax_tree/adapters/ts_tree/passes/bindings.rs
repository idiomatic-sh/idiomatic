//! Lazy per-file Elixir lexical scope and binding pass over `&[FlatNode<ElixirNodeKind, ElixirField>]`.

use super::super::constants::KERNEL_EXPORTS;
use super::super::schemas;
use super::super::types::{ExBindings, ExNode, ExScopeFactory, ExSourceText, NodeSlot};
use super::bindings_forms::{self, ClauseFormKind};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, NameText, Offset};
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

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

impl<I, F, S> ScopeBuilderServicePort<I> for ExScopeFactory<F, S>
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
pub(super) enum ExPatternAnchor {
    /// Use each bound identifier node itself as its declaration anchor.
    SelfNode,
    /// Use the enclosing declaration node (`BinaryOperator` match or generator) as the anchor.
    Enclosing(ExNode),
}

/// One pending work item for iterative Elixir lexical-scope traversal.
pub(super) enum ExWorkStep {
    /// Visit an AST node in Elixir lexical scope order.
    Visit(ExNode),
    /// Declare variable identifiers bound inside an Elixir pattern node.
    Pattern {
        /// Pattern AST node.
        node: ExNode,
        /// Anchor selection mode for bound identifiers.
        anchor_mode: ExPatternAnchor,
        /// Binding category for bound identifiers.
        category: ExBindingCategory,
    },
    /// Push a lexical scope frame for `node`.
    EnterScope(ExNode),
    /// Pop the innermost lexical scope frame.
    ExitScope,
}

/// Mutable Elixir walker feeding the shared `LexicalScopeServicePort`.
pub(super) struct ExScopeBuilder<'ast, S> {
    /// Flat preorder Elixir AST nodes.
    pub(super) nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    /// Parallel 1-to-1 operator tags.
    pub(super) operators: &'ast [ElixirOperator],
    /// Source text.
    pub(super) source: ExSourceText<'ast>,
    /// Shared arena-indexed lexical scope service.
    scope: S,
    /// O(1) declaration anchor span -> canonical `ExNode` table.
    anchors: FxHashMap<ByteSpan, ExNode>,
    /// Spans already bound to a scope frame.
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
    /// Explicit heap-allocated worklist stack for iterative AST traversal.
    work: Vec<ExWorkStep>,
    /// Parent scope ids paired with open `EnterScope` frames for debug validation.
    saved_scopes: Vec<LexicalScopeId>,
}

/// Build the Elixir lexical scope table and O(1) declaration anchors for `nodes`.
pub(in super::super) fn collect_bindings<S>(
    scope: S,
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    source: ExSourceText<'_>,
) -> ExBindings<S>
where
    S: LexicalScopeServicePort,
{
    let root = ExNode(0_u32);
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([schemas::node_span(nodes, root)]);
    let mut builder = ExScopeBuilder {
        nodes,
        operators,
        source,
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

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
///
/// Uses O(depth + sibling-skips) top-down `subtree_end` descent over `&[FlatNode]`.
pub(in super::super) fn push_ancestors(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    target: ExNode,
    ancestors: &mut Vec<ExNode>,
) {
    if target.0 == 0_u32 {
        return;
    }
    let mut cur = 0_u32;
    while cur < target.0 {
        let Some(&flat) = nodes.get(schemas::u32_to_usize(cur)) else {
            break;
        };
        let end = u32::from(flat.subtree_end());
        if target.0 >= end {
            break;
        }
        ancestors.push(ExNode(cur));
        let mut child = cur.saturating_add(1_u32);
        let mut next = cur;
        while child < end {
            let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let cend = u32::from(cflat.subtree_end());
            if child <= target.0 && target.0 < cend {
                next = child;
                break;
            }
            child = cend;
        }
        if next == cur {
            break;
        }
        cur = next;
    }
}

impl<S> ExScopeBuilder<'_, S>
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
    pub(super) fn push_step(&mut self, step: ExWorkStep) {
        self.work.push(step);
    }

    /// Reverse items pushed since `base` so forward-enqueued steps pop in execution order.
    pub(super) fn reverse_work_from(&mut self, base: usize) {
        if let Some(pushed) = self.work.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push a lexical scope frame for `node` and record its parent scope for restoration checks.
    pub(super) fn enter_scope(&mut self, node: ExNode) {
        let saved = self.scope.current_scope();
        let raw_span = schemas::node_span(self.nodes, node);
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
        anchor: ExNode,
        category: ExBindingCategory,
    ) {
        let node_span = schemas::node_span(self.nodes, anchor);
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
    fn record_read(&mut self, node: ExNode) {
        let span = schemas::node_span(self.nodes, node);
        let name = schemas::node_text(self.nodes, node, self.source);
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
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        match flat.kind() {
            ElixirNodeKind::Identifier => {
                let name = schemas::flat_text(flat, self.source);
                if !name.is_empty() && name != "_" {
                    let span = schemas::flat_span(flat);
                    let anchor = match anchor_mode {
                        ExPatternAnchor::SelfNode => node,
                        ExPatternAnchor::Enclosing(enclosing) => enclosing,
                    };
                    self.declare(EX_VAR_NS, name, span, anchor, category);
                }
            }
            ElixirNodeKind::UnaryOperator => {
                self.step_unary_pattern(node, anchor_mode, category);
            }
            ElixirNodeKind::BinaryOperator => {
                self.step_binary_pattern(node, anchor_mode, category);
            }
            ElixirNodeKind::Pair => {
                if let NodeSlot::Present(val) =
                    schemas::child_by_field(self.nodes, node, ElixirField::Value)
                {
                    self.work.push(ExWorkStep::Pattern {
                        node: val,
                        anchor_mode,
                        category,
                    });
                }
            }
            ElixirNodeKind::Struct
            | ElixirNodeKind::Alias
            | ElixirNodeKind::Atom
            | ElixirNodeKind::Integer
            | ElixirNodeKind::Float
            | ElixirNodeKind::Char
            | ElixirNodeKind::Boolean
            | ElixirNodeKind::Nil
            | ElixirNodeKind::String
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::Sigil
            | ElixirNodeKind::Dot
            | ElixirNodeKind::Call => {}
            ElixirNodeKind::Source
            | ElixirNodeKind::AccessCall
            | ElixirNodeKind::AfterBlock
            | ElixirNodeKind::AnonymousFunction
            | ElixirNodeKind::Arguments
            | ElixirNodeKind::Bitstring
            | ElixirNodeKind::Block
            | ElixirNodeKind::Body
            | ElixirNodeKind::CatchBlock
            | ElixirNodeKind::DoBlock
            | ElixirNodeKind::ElseBlock
            | ElixirNodeKind::EscapeSequence
            | ElixirNodeKind::Interpolation
            | ElixirNodeKind::Keyword
            | ElixirNodeKind::Keywords
            | ElixirNodeKind::List
            | ElixirNodeKind::Map
            | ElixirNodeKind::MapContent
            | ElixirNodeKind::OperatorIdentifier
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedContent
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::RescueBlock
            | ElixirNodeKind::SigilModifiers
            | ElixirNodeKind::SigilName
            | ElixirNodeKind::StabClause
            | ElixirNodeKind::Tuple => {
                self.push_pattern_children(node, anchor_mode, category);
            }
        }
    }

    /// Handle a unary operator (`^`, `@`, or sign) inside a pattern.
    fn step_unary_pattern(
        &mut self,
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let op = schemas::node_op(self.operators, node);
        if op == ElixirOperator::Caret {
            if let NodeSlot::Present(operand) =
                schemas::child_by_field(self.nodes, node, ElixirField::Operand)
            {
                self.work.push(ExWorkStep::Visit(operand));
            }
            return;
        }
        if op == ElixirOperator::At {
            return;
        }
        if let NodeSlot::Present(operand) =
            schemas::child_by_field(self.nodes, node, ElixirField::Operand)
        {
            self.work.push(ExWorkStep::Pattern {
                node: operand,
                anchor_mode,
                category,
            });
        }
    }

    /// Handle a binary operator (`\\`, `::`, `in`, or match/cons/concat) inside a pattern.
    fn step_binary_pattern(
        &mut self,
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let op = schemas::node_op(self.operators, node);
        if op == ElixirOperator::Default {
            if let NodeSlot::Present(left) =
                schemas::child_by_field(self.nodes, node, ElixirField::Left)
            {
                self.work.push(ExWorkStep::Pattern {
                    node: left,
                    anchor_mode,
                    category,
                });
            }
            if let NodeSlot::Present(right) =
                schemas::child_by_field(self.nodes, node, ElixirField::Right)
            {
                self.work.push(ExWorkStep::Visit(right));
            }
            return;
        }
        if matches!(op, ElixirOperator::DoubleColon | ElixirOperator::In) {
            if let NodeSlot::Present(left) =
                schemas::child_by_field(self.nodes, node, ElixirField::Left)
            {
                self.work.push(ExWorkStep::Pattern {
                    node: left,
                    anchor_mode,
                    category,
                });
            }
            return;
        }
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, node, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Pattern {
                node: right,
                anchor_mode,
                category,
            });
        }
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, node, ElixirField::Left)
        {
            self.work.push(ExWorkStep::Pattern {
                node: left,
                anchor_mode,
                category,
            });
        }
    }

    /// Push direct AST children of `node` as `ExWorkStep::Pattern` items in reverse grammar order.
    fn push_pattern_children(
        &mut self,
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let base = self.work.len();
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            self.work.push(ExWorkStep::Pattern {
                node: ExNode(child),
                anchor_mode,
                category,
            });
            child = u32::from(cflat.subtree_end());
        }
        self.reverse_work_from(base);
    }

    /// Process one AST node in Elixir lexical scope order and enqueue child work onto `self.work`.
    fn step_visit(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        match flat.kind() {
            ElixirNodeKind::Call => {
                self.step_call(node);
            }
            ElixirNodeKind::AnonymousFunction => {
                self.step_anonymous_function(node);
            }
            ElixirNodeKind::BinaryOperator if self.step_binary_operator(node) == Flag::Raised => {}
            ElixirNodeKind::Dot => {
                self.push_dot_children(node);
            }
            ElixirNodeKind::Identifier => {
                self.record_read(node);
            }
            ElixirNodeKind::Alias => {
                let span = schemas::flat_span(flat);
                let name = schemas::flat_text(flat, self.source);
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
            }
            ElixirNodeKind::Integer
            | ElixirNodeKind::Float
            | ElixirNodeKind::Char
            | ElixirNodeKind::Boolean
            | ElixirNodeKind::Nil
            | ElixirNodeKind::Atom
            | ElixirNodeKind::Keyword
            | ElixirNodeKind::QuotedContent
            | ElixirNodeKind::EscapeSequence
            | ElixirNodeKind::SigilName
            | ElixirNodeKind::SigilModifiers
            | ElixirNodeKind::OperatorIdentifier => {}
            ElixirNodeKind::Source
            | ElixirNodeKind::AccessCall
            | ElixirNodeKind::AfterBlock
            | ElixirNodeKind::Arguments
            | ElixirNodeKind::BinaryOperator
            | ElixirNodeKind::Bitstring
            | ElixirNodeKind::Block
            | ElixirNodeKind::Body
            | ElixirNodeKind::CatchBlock
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::DoBlock
            | ElixirNodeKind::ElseBlock
            | ElixirNodeKind::Interpolation
            | ElixirNodeKind::Keywords
            | ElixirNodeKind::List
            | ElixirNodeKind::Map
            | ElixirNodeKind::MapContent
            | ElixirNodeKind::Pair
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::RescueBlock
            | ElixirNodeKind::Sigil
            | ElixirNodeKind::StabClause
            | ElixirNodeKind::String
            | ElixirNodeKind::Struct
            | ElixirNodeKind::Tuple
            | ElixirNodeKind::UnaryOperator => {
                self.push_ast_children(node);
            }
        }
    }

    /// Push direct AST children of a `Dot` node in reverse order, skipping member-name `right`.
    fn push_dot_children(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let base = self.work.len();
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if !(cflat.kind() == ElixirNodeKind::Identifier && cflat.field() == ElixirField::Right)
            {
                self.work.push(ExWorkStep::Visit(ExNode(child)));
            }
            child = u32::from(cflat.subtree_end());
        }
        self.reverse_work_from(base);
    }

    /// Push all direct AST children of `node` onto `self.work` in reverse grammar order.
    pub(super) fn push_ast_children(&mut self, node: ExNode) {
        let base = self.work.len();
        self.enqueue_ast_children_forward(node);
        self.reverse_work_from(base);
    }

    /// Append direct AST children of `node` onto `self.work` in forward grammar order.
    pub(super) fn enqueue_ast_children_forward(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            self.work.push(ExWorkStep::Visit(ExNode(child)));
            child = u32::from(cflat.subtree_end());
        }
    }

    /// Handle `=` match expressions: evaluate RHS first, then declare LHS pattern bindings.
    fn step_binary_operator(&mut self, node: ExNode) -> Flag {
        if schemas::node_op(self.operators, node) != ElixirOperator::Match {
            return Flag::Lowered;
        }
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, node, ElixirField::Left)
        {
            self.work.push(ExWorkStep::Pattern {
                node: left,
                anchor_mode: ExPatternAnchor::Enclosing(node),
                category: ExBindingCategory::Variable,
            });
        }
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, node, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Visit(right));
        }
        Flag::Raised
    }

    /// Enqueue an `AnonymousFunction` (`fn ... end`), giving each `StabClause` its own scope.
    fn step_anonymous_function(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let base = self.work.len();
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if cflat.kind() == ElixirNodeKind::StabClause {
                self.enqueue_pattern_stab_clause_forward(
                    ExNode(child),
                    ExBindingCategory::Parameter,
                );
            } else {
                self.work.push(ExWorkStep::Visit(ExNode(child)));
            }
            child = u32::from(cflat.subtree_end());
        }
        self.reverse_work_from(base);
    }

    /// Append a pattern-binding `StabClause` (`pat [when guard] -> body`) in forward execution order.
    pub(super) fn enqueue_pattern_stab_clause_forward(
        &mut self,
        clause: ExNode,
        category: ExBindingCategory,
    ) {
        self.work.push(ExWorkStep::EnterScope(clause));
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Left)
            && let Some(&lflat) = self.nodes.get(schemas::u32_to_usize(left.0))
        {
            if lflat.kind() == ElixirNodeKind::BinaryOperator
                && schemas::node_op(self.operators, left) == ElixirOperator::When
            {
                if let NodeSlot::Present(pat) =
                    schemas::child_by_field(self.nodes, left, ElixirField::Left)
                {
                    self.work.push(ExWorkStep::Pattern {
                        node: pat,
                        anchor_mode: ExPatternAnchor::SelfNode,
                        category,
                    });
                }
                if let NodeSlot::Present(guard) =
                    schemas::child_by_field(self.nodes, left, ElixirField::Right)
                {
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
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Visit(right));
        }
        self.work.push(ExWorkStep::ExitScope);
    }

    /// Append a `cond` `StabClause` (where `left` is an expression) in forward execution order.
    pub(super) fn enqueue_cond_stab_clause_forward(&mut self, clause: ExNode) {
        self.work.push(ExWorkStep::EnterScope(clause));
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Left)
        {
            self.work.push(ExWorkStep::Visit(left));
        }
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Visit(right));
        }
        self.work.push(ExWorkStep::ExitScope);
    }

    /// Enqueue an Elixir `Call` expression, delegating special forms to `bindings_forms`.
    fn step_call(&mut self, node: ExNode) {
        let NodeSlot::Present(target) =
            schemas::child_by_field(self.nodes, node, ElixirField::Target)
        else {
            self.push_ast_children(node);
            return;
        };
        let Some(&tflat) = self.nodes.get(schemas::u32_to_usize(target.0)) else {
            self.push_ast_children(node);
            return;
        };
        if tflat.kind() != ElixirNodeKind::Identifier {
            self.push_ast_children(node);
            return;
        }
        let callee = schemas::flat_text(tflat, self.source);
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
            _ => self.push_ast_children(node),
        }
    }
}
