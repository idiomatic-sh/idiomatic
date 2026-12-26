//! Lazy per-file Bash scope and variable/function binding pass producing pure `ScopeAction`s.

use super::super::constants::BASH_BUILTIN_VARIABLES;
use super::super::schemas;
use super::super::types::{BashNode, BindingCategory, GrammarTables, ScopeAction, SourceText};
use crate::domain::labels::types::Field;
use core::num::NonZeroU16;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use std::collections::HashSet;
use tree_sitter::{Node as TsNode, Tree};

/// Lexical namespace for Bash variables.
pub(in super::super) const NAMESPACE_VAR: NamespaceId = NamespaceId(0);
/// Lexical namespace for Bash shell functions.
pub(in super::super) const NAMESPACE_FUNC: NamespaceId = NamespaceId(1);

/// Pure-data Bash walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
struct Builder<'ast, 'a> {
    /// Source text.
    source: SourceText<'ast>,
    /// Source byte length for span clamping.
    source_len: Offset,
    /// Precomputed grammar tables.
    tables: &'a GrammarTables,
    /// Built-in Bash shell variable names.
    builtins: HashSet<&'static str>,
    /// Hoisted shell function names in this script.
    known_funcs: HashSet<&'ast str>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: HashSet<ByteSpan>,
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
    let mut scope_spans = HashSet::new();
    scope_spans.extend([schemas::node_span(root, source_len)]);
    let mut builder = Builder {
        source,
        source_len,
        tables,
        builtins: BASH_BUILTIN_VARIABLES.iter().copied().collect(),
        known_funcs: HashSet::new(),
        scope_spans,
        synth_scope: 0_u32,
        scope_depth: 0_usize,
        in_arithmetic: Flag::Lowered,
        actions: Vec::new(),
    };
    builder.hoist_functions(root);
    builder.visit_children(root);
    builder.actions
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors<'ast>(
    target: TsNode<'ast>,
    tables: &GrammarTables,
    ancestors: &mut Vec<BashNode<'ast>>,
) {
    let start = ancestors.len();
    let mut cursor = target.parent();
    while let Some(parent) = cursor {
        if schemas::is_ast(tables, parent.kind_id()) == Flag::Raised {
            ancestors.push(BashNode {
                raw: parent,
                field_code: resolve_field_code(parent, tables),
            });
        }
        cursor = parent.parent();
    }
    if let Some(pushed) = ancestors.get_mut(start..) {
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

/// Resolve the incoming grammar `FieldCode` of `ts_node` relative to its parent.
fn resolve_field_code(ts_node: TsNode<'_>, tables: &GrammarTables) -> FieldCode {
    let Some(parent) = ts_node.parent() else {
        return FieldCode::NO_FIELD;
    };
    let mut cursor = parent.walk();
    if cursor
        .goto_first_child_for_byte(ts_node.start_byte())
        .is_some()
    {
        loop {
            let child = cursor.node();
            if child.id() == ts_node.id() {
                return cursor
                    .field_id()
                    .map_or(FieldCode::NO_FIELD, |raw_id| {
                        schemas::field_code(tables, raw_id.get())
                    });
            }
            if child.start_byte() > ts_node.start_byte() || !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    FieldCode::NO_FIELD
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
        let raw_span = schemas::node_span(node, self.source_len);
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
        if has_same_span_child(node) == Flag::Lowered && !self.scope_spans.contains(&span) {
            self.actions.push(ScopeAction::RecordNodeScope(span));
        }
    }

    /// Build a canonical `BashNode` anchor for `anchor`.
    fn make_anchor(&self, anchor: TsNode<'ast>) -> BashNode<'ast> {
        BashNode {
            raw: anchor,
            field_code: resolve_field_code(anchor, self.tables),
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
        let node_span = schemas::node_span(anchor, self.source_len);
        self.actions.push(ScopeAction::RecordNodeScope(decl_span));
        self.actions.push(ScopeAction::Declare {
            namespace: NAMESPACE_VAR,
            name,
            category,
            decl_span,
            node_span,
            placement,
            anchor: self.make_anchor(anchor),
        });
    }

    /// Declare a function symbol in the script root scope.
    fn declare_func(&mut self, name: &'ast str, decl_span: ByteSpan, anchor: TsNode<'ast>) {
        let node_span = schemas::node_span(anchor, self.source_len);
        self.known_funcs.extend([name]);
        self.actions.push(ScopeAction::RecordNodeScope(decl_span));
        self.actions.push(ScopeAction::Declare {
            namespace: NAMESPACE_FUNC,
            name,
            category: BindingCategory::Function,
            decl_span,
            node_span,
            placement: DeclPlacement::CurrentScope,
            anchor: self.make_anchor(anchor),
        });
    }

    /// Record a variable reference occurrence at `node`.
    fn record_var_ref(&mut self, node: TsNode<'ast>, access: BindingAccess) {
        let span = schemas::node_span(node, self.source_len);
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
                    let span = schemas::node_span(name_node, self.source_len);
                    self.declare_func(name, span, node);
                }
            }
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
    }

    /// Visit `node` in Bash execution/lexical order.
    fn visit(&mut self, node: TsNode<'ast>) {
        if node.kind() == "function_definition" {
            self.visit_function(node);
            return;
        }
        let span = schemas::node_span(node, self.source_len);
        self.record_scope(node, span);

        match node.kind() {
            "declaration_command" => self.visit_declaration(node),
            "variable_assignment" => {
                self.visit_assignment(
                    node,
                    BindingCategory::Variable,
                    DeclPlacement::RootOrEnclosing,
                );
            }
            "for_statement" => self.visit_for(node),
            "simple_expansion" => self.visit_simple_expansion(node),
            "expansion" => self.visit_expansion(node),
            "arithmetic_expansion" | "c_style_for_statement" => self.visit_arithmetic_subtree(node),
            "test_command" => {
                let is_arith = node
                    .child(0_u32)
                    .is_some_and(|first| first.kind() == "((");
                if is_arith {
                    self.visit_arithmetic_subtree(node);
                } else {
                    self.visit_children(node);
                }
            }
            "command" => self.visit_command(node),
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

    /// Visit a `function_definition` inside a dedicated child scope.
    fn visit_function(&mut self, node: TsNode<'ast>) {
        let body_id = schemas::ts_field_id_for(self.tables, Field::Body);
        self.push_scope(node);
        if let Some(body) = node.child_by_field_id(body_id) {
            self.visit(body);
        }
        self.pop_scope();
    }

    /// Visit a `declaration_command` (`local`, `export`, `declare`, `readonly`, `typeset`).
    fn visit_declaration(&mut self, node: TsNode<'ast>) {
        let keyword = node.child(0_u32).map_or("", |tok| tok.kind());
        let mut has_global_flag = Flag::Lowered;
        let mut has_export_flag = Flag::Lowered;
        let mut has_readonly_flag = Flag::Lowered;
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "word" {
                let word = schemas::node_text(child, self.source);
                if word.starts_with('-') {
                    if word.contains('g') {
                        has_global_flag = Flag::Raised;
                    }
                    if word.contains('x') {
                        has_export_flag = Flag::Raised;
                    }
                    if word.contains('r') {
                        has_readonly_flag = Flag::Raised;
                    }
                }
            }
        }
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

        let mut arg_cursor = node.walk();
        for child in node.named_children(&mut arg_cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) != Flag::Raised {
                continue;
            }
            match child.kind() {
                "variable_assignment" => self.visit_assignment(child, category, placement),
                "variable_name" => {
                    let name = schemas::node_text(child, self.source);
                    if !name.is_empty() {
                        let span = schemas::node_span(child, self.source_len);
                        if category == BindingCategory::Export {
                            let node_span = schemas::node_span(node, self.source_len);
                            self.actions.push(ScopeAction::RefOrDeclare {
                                name,
                                decl_span: span,
                                node_span,
                                ref_access: BindingAccess::Read,
                                category,
                                placement,
                                builtin: self.builtin_status(name),
                                anchor: self.make_anchor(node),
                            });
                        } else {
                            self.declare_var(name, span, node, category, placement);
                        }
                    }
                }
                _ => self.visit(child),
            }
        }
    }

    /// Visit a `variable_assignment` (`name=value` or `arr[idx]=value`).
    fn visit_assignment(
        &mut self,
        node: TsNode<'ast>,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        let value_id = schemas::ts_field_id_for(self.tables, Field::Value);
        let index_id = schemas::ts_field_id_for(self.tables, Field::Index);
        if let Some(val) = node.child_by_field_id(value_id) {
            self.visit(val);
        }
        if let Some(lhs) = node.child_by_field_id(name_id) {
            let var_node = if lhs.kind() == "subscript" {
                if let Some(idx_node) = lhs.child_by_field_id(index_id) {
                    self.visit_arithmetic_subtree(idx_node);
                }
                lhs.child_by_field_id(name_id)
            } else {
                Some(lhs)
            };
            if let Some(target_var) = var_node {
                let name = schemas::node_text(target_var, self.source);
                if !name.is_empty() {
                    let span = schemas::node_span(target_var, self.source_len);
                    self.declare_var(name, span, node, category, placement);
                }
            }
        }
    }

    /// Visit a `for var in words; do ... done` statement.
    fn visit_for(&mut self, node: TsNode<'ast>) {
        let var_id = schemas::ts_field_id_for(self.tables, Field::Variable);
        let body_id = schemas::ts_field_id_for(self.tables, Field::Body);
        let value_id = schemas::ts_field_id_for(self.tables, Field::Value);
        let mut cursor = node.walk();
        if let Some(fid) = NonZeroU16::new(value_id) {
            for child in node.children_by_field_id(fid, &mut cursor) {
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                    self.visit(child);
                }
            }
        }
        if let Some(var_node) = node.child_by_field_id(var_id) {
            let name = schemas::node_text(var_node, self.source);
            if !name.is_empty() {
                let span = schemas::node_span(var_node, self.source_len);
                self.declare_var(
                    name,
                    span,
                    node,
                    BindingCategory::Variable,
                    DeclPlacement::RootOrEnclosing,
                );
            }
        }
        if let Some(body) = node.child_by_field_id(body_id) {
            self.visit(body);
        }
    }

    /// Visit a `$var` `simple_expansion`.
    fn visit_simple_expansion(&mut self, node: TsNode<'ast>) {
        if let Some(inner) = node.named_child(0_u32) {
            if inner.kind() == "variable_name" {
                self.record_var_ref(inner, BindingAccess::Read);
            } else if inner.kind() == "special_variable_name" {
                let span = schemas::node_span(node, self.source_len);
                self.actions.push(ScopeAction::RecordRef {
                    namespace: NAMESPACE_VAR,
                    name: schemas::node_text(inner, self.source),
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::Builtin,
                });
            } else {
                self.visit_children(node);
            }
        }
    }

    /// Visit a `${...}` `expansion`.
    fn visit_expansion(&mut self, node: TsNode<'ast>) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        let index_id = schemas::ts_field_id_for(self.tables, Field::Index);
        let op_id = schemas::ts_field_id_for(self.tables, Field::Operator);
        let is_default_assign = node
            .child_by_field_id(op_id)
            .is_some_and(|op| matches!(op.kind(), ":=" | "="));
        let mut cursor = node.walk();
        let mut saw_target = Flag::Lowered;
        for child in node.named_children(&mut cursor) {
            if schemas::is_ast(self.tables, child.kind_id()) != Flag::Raised {
                continue;
            }
            if saw_target == Flag::Lowered && child.kind() == "variable_name" {
                saw_target = Flag::Raised;
                if is_default_assign {
                    let name = schemas::node_text(child, self.source);
                    let span = schemas::node_span(child, self.source_len);
                    self.declare_var(
                        name,
                        span,
                        node,
                        BindingCategory::Variable,
                        DeclPlacement::RootOrEnclosing,
                    );
                } else {
                    self.record_var_ref(child, BindingAccess::Read);
                }
            } else if saw_target == Flag::Lowered && child.kind() == "subscript" {
                saw_target = Flag::Raised;
                if let Some(arr_var) = child.child_by_field_id(name_id) {
                    self.record_var_ref(arr_var, BindingAccess::Read);
                }
                if let Some(idx_node) = child.child_by_field_id(index_id) {
                    self.visit_arithmetic_subtree(idx_node);
                }
            } else {
                self.visit(child);
            }
        }
    }

    /// Visit an arithmetic context where bare `variable_name` tokens are variable reads/writes.
    fn visit_arithmetic_subtree(&mut self, node: TsNode<'ast>) {
        let saved = self.in_arithmetic;
        self.in_arithmetic = Flag::Raised;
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
            if let Some(rhs) = node.child_by_field_id(right_id) {
                self.visit_arithmetic_subtree(rhs);
            }
            if let Some(lhs) = node.child_by_field_id(left_id) {
                if lhs.kind() == "variable_name" {
                    let name = schemas::node_text(lhs, self.source);
                    let span = schemas::node_span(lhs, self.source_len);
                    let node_span = schemas::node_span(node, self.source_len);
                    let access = if op_node.kind() == "=" {
                        BindingAccess::Write
                    } else {
                        BindingAccess::ReadWrite
                    };
                    self.actions.push(ScopeAction::RefOrDeclare {
                        name,
                        decl_span: span,
                        node_span,
                        ref_access: access,
                        category: BindingCategory::Variable,
                        placement: DeclPlacement::RootOrEnclosing,
                        builtin: self.builtin_status(name),
                        anchor: self.make_anchor(node),
                    });
                } else {
                    self.visit_arithmetic_subtree(lhs);
                }
            }
            self.in_arithmetic = saved;
            return;
        }
        self.visit_children(node);
        self.in_arithmetic = saved;
    }

    /// Visit a simple `command`, resolving calls to declared shell functions.
    fn visit_command(&mut self, node: TsNode<'ast>) {
        let name_id = schemas::ts_field_id_for(self.tables, Field::Name);
        if let Some(cmd_name) = node.child_by_field_id(name_id)
            && cmd_name.named_child_count() == 1_usize
            && let Some(word_node) = cmd_name.named_child(0_u32)
            && word_node.kind() == "word"
        {
            let name = schemas::node_text(word_node, self.source);
            if self.known_funcs.contains(name) {
                let span = schemas::node_span(word_node, self.source_len);
                self.actions.push(ScopeAction::RecordRef {
                    namespace: NAMESPACE_FUNC,
                    name,
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::User,
                });
            }
        }
        self.visit_children(node);
    }
}
