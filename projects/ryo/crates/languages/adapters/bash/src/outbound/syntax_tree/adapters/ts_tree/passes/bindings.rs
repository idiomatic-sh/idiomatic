//! Lazy per-file Bash scope and variable/function binding pass producing pure `ScopeAction`s.

use super::super::constants::BASH_BUILTIN_VARIABLES;
use super::super::schemas;
use super::super::types::{
    BashNode, BindingCategory, GrammarTables, RootNodeId, ScopeAction, SourceText,
};
use super::bindings_cursor;
use crate::domain::labels::types::Field;
use core::num::NonZeroU16;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};
use tree_sitter::{Node as TsNode, Tree};

/// Lexical namespace for Bash variables.
pub(in super::super) const NAMESPACE_VAR: NamespaceId = NamespaceId(0);
/// Lexical namespace for Bash shell functions.
pub(in super::super) const NAMESPACE_FUNC: NamespaceId = NamespaceId(1);

/// Pure-data Bash walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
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
    /// Built-in Bash shell variable names.
    builtins: FxHashSet<&'static str>,
    /// Hoisted shell function names in this script.
    known_funcs: FxHashSet<&'ast str>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
    /// Active lexical scope nesting depth (`0` at script root).
    scope_depth: usize,
    /// Whether the walker is currently inside an arithmetic context (`$(( ))`, `(( ))`, subscript).
    in_arithmetic: Flag,
    /// Ordered pure-data scope and binding actions.
    actions: Vec<ScopeAction<'ast>>,
}

/// Collect ordered Bash lexical scope and binding actions for `tree`.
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
        builtins: BASH_BUILTIN_VARIABLES.iter().copied().collect(),
        known_funcs: FxHashSet::with_hasher(FxBuildHasher),
        scope_spans,
        synth_scope: 0_u32,
        scope_depth: 0_usize,
        in_arithmetic: Flag::Lowered,
        actions: Vec::new(),
    };
    builder.hoist_functions(root);
    builder.run_visit(root);
    builder.actions
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors<'ast>(
    root: TsNode<'ast>,
    target: TsNode<'ast>,
    tables: &GrammarTables,
    ancestors: &mut Vec<BashNode<'ast>>,
) {
    bindings_cursor::push_ancestors(root, target, tables, ancestors);
}

impl<'ast> Builder<'ast, '_> {
    /// Classify whether `name` is a standard Bash built-in shell variable.
    fn builtin_status(&self, name: &str) -> BuiltinStatus {
        if self.builtins.contains(name) {
            BuiltinStatus::Builtin
        } else {
            BuiltinStatus::User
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
        self.scope_depth = self.scope_depth.saturating_add(1_usize);
        self.actions.push(ScopeAction::PushScope(scope_span));
    }

    /// Pop the active lexical scope frame.
    fn pop_scope(&mut self) {
        self.scope_depth = self.scope_depth.saturating_sub(1_usize);
        self.actions.push(ScopeAction::PopScope);
    }

    /// Record `node`'s owning scope when no same-span child or existing scope owns that span.
    fn record_scope(&mut self, node: TsNode<'ast>, span: ByteSpan) {
        if bindings_cursor::has_same_span_child(node) == Flag::Lowered
            && !self.scope_spans.contains(&span)
        {
            self.actions.push(ScopeAction::RecordNodeScope(span));
        }
    }

    /// Declare or update a variable binding and record its declaration occurrence.
    fn declare_var(
        &mut self,
        name: &'ast str,
        decl_span: ByteSpan,
        anchor: TsNode<'ast>,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
        let node_span = schemas::node_span(anchor, self.root_id, self.source_len);
        self.actions.push(ScopeAction::RecordNodeScope(decl_span));
        self.actions.push(ScopeAction::Declare {
            namespace: NAMESPACE_VAR,
            name,
            category,
            decl_span,
            node_span,
            placement,
            anchor: bindings_cursor::make_anchor(self.root, self.root_id, anchor, self.tables),
        });
    }

    /// Declare a function symbol in the script root scope.
    fn declare_func(&mut self, name: &'ast str, decl_span: ByteSpan, anchor: TsNode<'ast>) {
        let node_span = schemas::node_span(anchor, self.root_id, self.source_len);
        self.known_funcs.extend([name]);
        self.actions.push(ScopeAction::RecordNodeScope(decl_span));
        self.actions.push(ScopeAction::Declare {
            namespace: NAMESPACE_FUNC,
            name,
            category: BindingCategory::Function,
            decl_span,
            node_span,
            placement: DeclPlacement::CurrentScope,
            anchor: bindings_cursor::make_anchor(self.root, self.root_id, anchor, self.tables),
        });
    }

    /// Record a variable reference occurrence at `node`.
    fn record_var_ref(&mut self, node: TsNode<'ast>, access: BindingAccess) {
        let span = schemas::node_span(node, self.root_id, self.source_len);
        let name = schemas::node_text(node, self.source);
        self.actions.push(ScopeAction::RecordNodeScope(span));
        self.actions.push(ScopeAction::RecordRef {
            namespace: NAMESPACE_VAR,
            name,
            span,
            access,
            builtin: self.builtin_status(name),
        });
    }

    /// Push named AST children of `node` onto `stack` in reverse grammar order.
    fn push_ast_children(&self, node: TsNode<'ast>, stack: &mut Vec<TsNode<'ast>>) {
        let mut cursor = node.walk();
        let base = stack.len();
        for child in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                stack.push(child);
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push named AST children of `node` as `VisitStep::Visit` items in reverse grammar order.
    fn push_visit_children(&self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        let mut cursor = node.walk();
        let base = stack.len();
        for child in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                stack.push(VisitStep::Visit(child));
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Hoist all top-level and nested function definitions so forward calls resolve cleanly.
    fn hoist_functions(&mut self, root: TsNode<'ast>) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if node.kind() == "function_definition"
                && let Some(name_node) = node.child_by_field_id(name_id)
            {
                let name = schemas::node_text(name_node, self.source);
                if !name.is_empty() {
                    let span = schemas::node_span(name_node, self.root_id, self.source_len);
                    self.declare_func(name, span, node);
                }
            }
            self.push_ast_children(node, &mut stack);
        }
    }

    /// Iteratively visit all AST descendants of `root` in Bash execution/lexical order.
    fn run_visit(&mut self, root: TsNode<'ast>) {
        let mut stack = Vec::with_capacity(64_usize);
        self.push_visit_children(root, &mut stack);
        while let Some(step) = stack.pop() {
            match step {
                VisitStep::Visit(node) => {
                    if node.kind() == "function_definition" {
                        let body_id = schemas::ts_field_id_for(self.tables, Field::Body);
                        self.push_scope(node);
                        stack.push(VisitStep::PopScope);
                        if let Some(body) = node.child_by_field_id(body_id) {
                            stack.push(VisitStep::Visit(body));
                        }
                        continue;
                    }
                    let span = schemas::node_span(node, self.root_id, self.source_len);
                    self.record_scope(node, span);

                    match node.kind() {
                        "declaration_command" => self.enqueue_declaration(node, &mut stack),
                        "variable_assignment" => self.enqueue_assignment(
                            node,
                            BindingCategory::Variable,
                            DeclPlacement::RootOrEnclosing,
                            &mut stack,
                        ),
                        "for_statement" => self.enqueue_for(node, &mut stack),
                        "simple_expansion" => self.step_simple_expansion(node, &mut stack),
                        "expansion" => self.enqueue_expansion(node, &mut stack),
                        "arithmetic_expansion" | "c_style_for_statement" => {
                            stack.push(VisitStep::EnterArith(node));
                        }
                        "test_command" => {
                            let is_arith =
                                node.child(0_u32).is_some_and(|first| first.kind() == "((");
                            if is_arith {
                                stack.push(VisitStep::EnterArith(node));
                            } else {
                                self.push_visit_children(node, &mut stack);
                            }
                        }
                        "command" => self.step_command(node, &mut stack),
                        "variable_name" => {
                            if self.in_arithmetic == Flag::Raised {
                                let name = schemas::node_text(node, self.source);
                                self.actions.push(ScopeAction::ArithReadIfUndeclared {
                                    name,
                                    span,
                                    builtin: self.builtin_status(name),
                                });
                            }
                        }
                        _ => self.push_visit_children(node, &mut stack),
                    }
                }
                VisitStep::PopScope => self.pop_scope(),
                VisitStep::RestoreArith(saved) => self.in_arithmetic = saved,
                VisitStep::EnterArith(node) => {
                    let saved = self.in_arithmetic;
                    self.in_arithmetic = Flag::Raised;
                    stack.push(VisitStep::RestoreArith(saved));
                    stack.push(VisitStep::ArithVisit(node));
                }
                VisitStep::ArithVisit(node) => self.step_arith_visit(node, &mut stack),
                VisitStep::ArithAssignVar { lhs, node, access } => {
                    self.record_arith_assign(lhs, node, access);
                }
                VisitStep::Assignment {
                    node,
                    category,
                    placement,
                } => self.enqueue_assignment(node, category, placement, &mut stack),
                VisitStep::DeclareVar {
                    target_var,
                    anchor,
                    category,
                    placement,
                } => {
                    let name = schemas::node_text(target_var, self.source);
                    if !name.is_empty() {
                        let span = schemas::node_span(target_var, self.root_id, self.source_len);
                        self.declare_var(name, span, anchor, category, placement);
                    }
                }
                VisitStep::DeclVarName {
                    var_node,
                    decl_node,
                    category,
                    placement,
                } => self.record_decl_var_name(var_node, decl_node, category, placement),
                VisitStep::RecordVarRead(node) => self.record_var_ref(node, BindingAccess::Read),
            }
        }
    }

    /// Record a bare `variable_name` argument of a `declaration_command`.
    fn record_decl_var_name(
        &mut self,
        var_node: TsNode<'ast>,
        decl_node: TsNode<'ast>,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
        let name = schemas::node_text(var_node, self.source);
        if name.is_empty() {
            return;
        }
        let span = schemas::node_span(var_node, self.root_id, self.source_len);
        if category == BindingCategory::Export {
            let node_span = schemas::node_span(decl_node, self.root_id, self.source_len);
            self.actions.push(ScopeAction::RefOrDeclare {
                name,
                decl_span: span,
                node_span,
                ref_access: BindingAccess::Read,
                category,
                placement,
                builtin: self.builtin_status(name),
                anchor: bindings_cursor::make_anchor(
                    self.root,
                    self.root_id,
                    decl_node,
                    self.tables,
                ),
            });
        } else {
            self.declare_var(name, span, decl_node, category, placement);
        }
    }

    /// Enqueue children of a `declaration_command` (`local`, `export`, `declare`, `readonly`, `typeset`).
    fn enqueue_declaration(&self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        let keyword = node.child(0_u32).map_or("", |tok| tok.kind());
        let mut flags = DeclFlags::new();
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "word" {
                let word = schemas::node_text(child, self.source);
                if word.starts_with('-') {
                    flags.scan_word(word);
                }
            }
        }
        let has_global_flag = flags.global;
        let has_export_flag = flags.export;
        let has_readonly_flag = flags.readonly;
        let in_func = self.scope_depth > 0_usize;
        let (category, placement) = if keyword == "export" || has_export_flag == Flag::Raised {
            (BindingCategory::Export, DeclPlacement::RootOrEnclosing)
        } else if keyword == "readonly" || has_readonly_flag == Flag::Raised {
            let place = if in_func && has_global_flag == Flag::Lowered && keyword != "readonly" {
                DeclPlacement::CurrentScope
            } else {
                DeclPlacement::RootOrEnclosing
            };
            (BindingCategory::Readonly, place)
        } else if keyword == "local"
            || (matches!(keyword, "declare" | "typeset")
                && in_func
                && has_global_flag == Flag::Lowered)
        {
            (BindingCategory::Local, DeclPlacement::CurrentScope)
        } else {
            (BindingCategory::Variable, DeclPlacement::RootOrEnclosing)
        };

        let base = stack.len();
        let mut arg_cursor = node.walk();
        for child in node.named_children(&mut arg_cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) != Flag::Raised {
                continue;
            }
            match child.kind() {
                "variable_assignment" => stack.push(VisitStep::Assignment {
                    node: child,
                    category,
                    placement,
                }),
                "variable_name" => stack.push(VisitStep::DeclVarName {
                    var_node: child,
                    decl_node: node,
                    category,
                    placement,
                }),
                _ => stack.push(VisitStep::Visit(child)),
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Enqueue a `variable_assignment` (`name=value` or `arr[idx]=value`).
    fn enqueue_assignment(
        &self,
        node: TsNode<'ast>,
        category: BindingCategory,
        placement: DeclPlacement,
        stack: &mut Vec<VisitStep<'ast>>,
    ) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        let value_id = schemas::ts_field_id_for(self.tables, Field::Value);
        let index_id = schemas::ts_field_id_for(self.tables, Field::Index);
        let base = stack.len();
        if let Some(val) = node.child_by_field_id(value_id) {
            stack.push(VisitStep::Visit(val));
        }
        if let Some(lhs) = node.child_by_field_id(name_id) {
            let var_node = if lhs.kind() == "subscript" {
                if let Some(idx_node) = lhs.child_by_field_id(index_id) {
                    stack.push(VisitStep::EnterArith(idx_node));
                }
                lhs.child_by_field_id(name_id)
            } else {
                Some(lhs)
            };
            if let Some(target_var) = var_node {
                stack.push(VisitStep::DeclareVar {
                    target_var,
                    anchor: node,
                    category,
                    placement,
                });
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Enqueue a `for var in words; do ... done` statement.
    fn enqueue_for(&self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        let var_id = schemas::ts_field_id_for(self.tables, Field::Variable);
        let body_id = schemas::ts_field_id_for(self.tables, Field::Body);
        let value_id = schemas::ts_field_id_for(self.tables, Field::Value);
        let base = stack.len();
        let mut cursor = node.walk();
        if let Some(fid) = NonZeroU16::new(value_id) {
            for child in node.children_by_field_id(fid, &mut cursor) {
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                    stack.push(VisitStep::Visit(child));
                }
            }
        }
        if let Some(var_node) = node.child_by_field_id(var_id) {
            stack.push(VisitStep::DeclareVar {
                target_var: var_node,
                anchor: node,
                category: BindingCategory::Variable,
                placement: DeclPlacement::RootOrEnclosing,
            });
        }
        if let Some(body) = node.child_by_field_id(body_id) {
            stack.push(VisitStep::Visit(body));
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Handle a `$var` `simple_expansion`.
    fn step_simple_expansion(&mut self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        if let Some(inner) = node.named_child(0_u32) {
            if inner.kind() == "variable_name" {
                stack.push(VisitStep::RecordVarRead(inner));
            } else if inner.kind() == "special_variable_name" {
                let span = schemas::node_span(node, self.root_id, self.source_len);
                self.actions.push(ScopeAction::RecordRef {
                    namespace: NAMESPACE_VAR,
                    name: schemas::node_text(inner, self.source),
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::Builtin,
                });
            } else {
                self.push_visit_children(node, stack);
            }
        }
    }

    /// Enqueue a `${...}` `expansion`.
    fn enqueue_expansion(&self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        let index_id = schemas::ts_field_id_for(self.tables, Field::Index);
        let op_id = schemas::ts_field_id_for(self.tables, Field::Operator);
        let is_default_assign = node
            .child_by_field_id(op_id)
            .is_some_and(|op| matches!(op.kind(), ":=" | "="));
        let base = stack.len();
        let mut cursor = node.walk();
        let mut saw_target = Flag::Lowered;
        for child in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) != Flag::Raised {
                continue;
            }
            if saw_target == Flag::Lowered && child.kind() == "variable_name" {
                saw_target = Flag::Raised;
                if is_default_assign {
                    stack.push(VisitStep::DeclareVar {
                        target_var: child,
                        anchor: node,
                        category: BindingCategory::Variable,
                        placement: DeclPlacement::RootOrEnclosing,
                    });
                } else {
                    stack.push(VisitStep::RecordVarRead(child));
                }
            } else if saw_target == Flag::Lowered && child.kind() == "subscript" {
                saw_target = Flag::Raised;
                if let Some(arr_var) = child.child_by_field_id(name_id) {
                    stack.push(VisitStep::RecordVarRead(arr_var));
                }
                if let Some(idx_node) = child.child_by_field_id(index_id) {
                    stack.push(VisitStep::EnterArith(idx_node));
                }
            } else {
                stack.push(VisitStep::Visit(child));
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Record an arithmetic assignment target variable after its RHS has been visited.
    fn record_arith_assign(
        &mut self,
        lhs: TsNode<'ast>,
        node: TsNode<'ast>,
        access: BindingAccess,
    ) {
        let name = schemas::node_text(lhs, self.source);
        let span = schemas::node_span(lhs, self.root_id, self.source_len);
        let node_span = schemas::node_span(node, self.root_id, self.source_len);
        self.actions.push(ScopeAction::RefOrDeclare {
            name,
            decl_span: span,
            node_span,
            ref_access: access,
            category: BindingCategory::Variable,
            placement: DeclPlacement::RootOrEnclosing,
            builtin: self.builtin_status(name),
            anchor: bindings_cursor::make_anchor(self.root, self.root_id, node, self.tables),
        });
    }

    /// Process one arithmetic expression node, pushing RHS before LHS assignments.
    fn step_arith_visit(&self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        let left_id = schemas::ts_field_id_for(self.tables, Field::Left);
        let right_id = schemas::ts_field_id_for(self.tables, Field::Right);
        let op_id = schemas::ts_field_id_for(self.tables, Field::Operator);
        if node.kind() == "binary_expression"
            && let Some(op_node) = node.child_by_field_id(op_id)
            && matches!(
                op_node.kind(),
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "&=" | "|=" | "^=" | "**="
            )
        {
            if let Some(lhs) = node.child_by_field_id(left_id) {
                if lhs.kind() == "variable_name" {
                    let access = if op_node.kind() == "=" {
                        BindingAccess::Write
                    } else {
                        BindingAccess::ReadWrite
                    };
                    stack.push(VisitStep::ArithAssignVar { lhs, node, access });
                } else {
                    stack.push(VisitStep::ArithVisit(lhs));
                }
            }
            if let Some(rhs) = node.child_by_field_id(right_id) {
                stack.push(VisitStep::ArithVisit(rhs));
            }
        } else {
            self.push_visit_children(node, stack);
        }
    }

    /// Handle a simple `command`, resolving calls to declared shell functions.
    fn step_command(&mut self, node: TsNode<'ast>, stack: &mut Vec<VisitStep<'ast>>) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        if let Some(cmd_name) = node.child_by_field_id(name_id)
            && cmd_name.named_child_count() == 1_usize
            && let Some(word_node) = cmd_name.named_child(0_u32)
            && word_node.kind() == "word"
        {
            let name = schemas::node_text(word_node, self.source);
            if self.known_funcs.contains(name) {
                let span = schemas::node_span(word_node, self.root_id, self.source_len);
                self.actions.push(ScopeAction::RecordRef {
                    namespace: NAMESPACE_FUNC,
                    name,
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::User,
                });
            }
        }
        self.push_visit_children(node, stack);
    }
}

/// Flags scanned from `-g` / `-x` / `-r` options on a Bash declaration command.
struct DeclFlags {
    /// `-g` global scope flag.
    global: Flag,
    /// `-x` export flag.
    export: Flag,
    /// `-r` readonly flag.
    readonly: Flag,
}

impl DeclFlags {
    /// Initialize all declaration flags lowered.
    const fn new() -> Self {
        Self {
            global: Flag::Lowered,
            export: Flag::Lowered,
            readonly: Flag::Lowered,
        }
    }

    /// Scan one option word (e.g. `-gx`) in a single byte pass to populate `self`.
    fn scan_word(&mut self, word: &str) {
        for &byte in word.as_bytes() {
            match byte {
                b'g' => self.global = Flag::Raised,
                b'x' => self.export = Flag::Raised,
                b'r' => self.readonly = Flag::Raised,
                _ => {}
            }
        }
    }
}

/// One pending work item for iterative Bash lexical-scope traversal.
enum VisitStep<'ast> {
    /// Visit an AST node in Bash execution/lexical order.
    Visit(TsNode<'ast>),
    /// Pop the active lexical scope frame after a function body finishes.
    PopScope,
    /// Restore `in_arithmetic` flag after leaving an arithmetic context.
    RestoreArith(Flag),
    /// Enter an arithmetic context rooted at `node`.
    EnterArith(TsNode<'ast>),
    /// Visit an arithmetic expression node.
    ArithVisit(TsNode<'ast>),
    /// Record an arithmetic assignment target variable after its RHS has been visited.
    ArithAssignVar {
        /// LHS `variable_name` node.
        lhs: TsNode<'ast>,
        /// Enclosing assignment `binary_expression` node.
        node: TsNode<'ast>,
        /// Write or read-write access kind.
        access: BindingAccess,
    },
    /// Visit a `variable_assignment` (`name=value` or `arr[idx]=value`).
    Assignment {
        /// Enclosing `variable_assignment` node.
        node: TsNode<'ast>,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Declare a variable binding at `target_var` anchored to `anchor`.
    DeclareVar {
        /// Bound `variable_name` node.
        target_var: TsNode<'ast>,
        /// Enclosing declaration anchor node.
        anchor: TsNode<'ast>,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Record a bare `variable_name` argument of a `declaration_command`.
    DeclVarName {
        /// Bare `variable_name` child node.
        var_node: TsNode<'ast>,
        /// Enclosing `declaration_command` node.
        decl_node: TsNode<'ast>,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Record a variable read occurrence at `node`.
    RecordVarRead(TsNode<'ast>),
}
