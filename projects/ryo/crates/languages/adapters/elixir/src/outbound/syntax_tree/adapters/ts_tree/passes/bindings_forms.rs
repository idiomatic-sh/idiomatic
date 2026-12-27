//! Elixir special-form lexical scope handlers (`defmodule`, `def`, `alias`, `case`, `cond`, `with`, `for`).

use super::super::schemas;
use super::bindings::{EX_MOD_NS, ExBindingCategory, ExPatternAnchor, ExScopeBuilder, ExWorkStep};
use crate::domain::labels::types::Field;
use ryo_language::Flag;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use tree_sitter::Node as TsNode;

/// Closed result of inspecting an `as:` alias option in a directive call.
enum ExAliasOverride<'ast> {
    /// No `as:` option supplied.
    Absent,
    /// Explicit `as: Alias` AST node.
    Alias(TsNode<'ast>),
}

/// Closed result of finding the first named child with a specific grammar kind.
enum NamedChildMatch<'ast> {
    /// Matching child node.
    Found(TsNode<'ast>),
    /// No child matched.
    Absent,
}

/// Whether a clause special form evaluates boolean conditions (`cond`) or patterns (`case`/`receive`/`try`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClauseFormKind {
    /// Condition-based `cond` clauses.
    Cond,
    /// Pattern-matching `case` / `receive` / `try` clauses.
    Pattern,
}

/// Locate the first direct named child of `node` whose kind equals `kind`.
fn find_named_child<'ast>(node: TsNode<'ast>, kind: &str) -> NamedChildMatch<'ast> {
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == kind {
            return NamedChildMatch::Found(child);
        }
    }
    NamedChildMatch::Absent
}

/// Visit `defmodule` / `defprotocol` / `defimpl` with its own module scope.
pub(super) fn visit_module_def<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
) where
    S: LexicalScopeServicePort,
{
    builder.enter_scope(node);
    let mut forms = SpecialFormBuilder { builder };
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == "do_block" {
            forms.hoist_module_functions(child);
        }
    }
    forms.builder.push_step(ExWorkStep::ExitScope);
    forms.builder.push_ast_children(node);
}

/// Visit `def` / `defp` / `defmacro` / `defmacrop` / `defguard` / `defguardp`.
pub(super) fn visit_function_def<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
) where
    S: LexicalScopeServicePort,
{
    let left_id = builder.tables.ts_field_id_for(Field::Left);
    let right_id = builder.tables.ts_field_id_for(Field::Right);
    let op_id = builder.tables.ts_field_id_for(Field::Operator);
    builder.enter_scope(node);
    builder.push_step(ExWorkStep::ExitScope);
    let base = builder.work_len();
    let mut forms = SpecialFormBuilder { builder };
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "arguments" => forms.enqueue_fn_arguments_forward(child, left_id, right_id, op_id),
            "do_block" => forms.builder.enqueue_ast_children_forward(child),
            _ => {}
        }
    }
    forms.builder.reverse_work_from(base);
}

/// Visit `alias` / `import` / `require` / `use` and record module alias bindings in `EX_MOD_NS`.
pub(super) fn visit_directive_call<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
) where
    S: LexicalScopeServicePort,
{
    let right_id = builder.tables.ts_field_id_for(Field::Right);
    let key_id = builder.tables.ts_field_id_for(Field::Key);
    let val_id = builder.tables.ts_field_id_for(Field::Value);
    let NamedChildMatch::Found(args) = find_named_child(node, "arguments") else {
        return;
    };
    let mut arg_cur = args.walk();
    let arg_list: Vec<TsNode<'ast>> = args
        .named_children(&mut arg_cur)
        .filter(|child| builder.tables.is_ast(child.kind_id()) == Flag::Raised)
        .collect();
    let Some(&first) = arg_list.first() else {
        return;
    };

    let mut alias_override = ExAliasOverride::Absent;
    if let Some(&second) = arg_list.get(1_usize)
        && second.kind() == "keywords"
    {
        let mut kw_cur = second.walk();
        for pair in second.named_children(&mut kw_cur) {
            if pair.kind() == "pair"
                && let Some(key_node) = pair.child_by_field_id(key_id)
                && schemas::node_text(key_node, builder.source)
                    .trim_end()
                    .strip_suffix(':')
                    == Some("as")
                && let Some(val_node) = pair.child_by_field_id(val_id)
                && val_node.kind() == "alias"
            {
                alias_override = ExAliasOverride::Alias(val_node);
            }
        }
    }

    if let ExAliasOverride::Alias(as_node) = alias_override {
        let short = schemas::node_text(as_node, builder.source);
        let span = schemas::node_span(as_node, builder.root_id, builder.source_len);
        builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
        return;
    }

    if first.kind() == "alias" {
        let raw = schemas::node_text(first, builder.source);
        let short = raw.rsplit('.').next().unwrap_or(raw).trim();
        let span = schemas::node_span(first, builder.root_id, builder.source_len);
        builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
    } else if first.kind() == "dot"
        && let Some(right) = first.child_by_field_id(right_id)
        && right.kind() == "tuple"
    {
        let mut tup_cur = right.walk();
        for elem in right.named_children(&mut tup_cur) {
            if elem.kind() == "alias" {
                let raw = schemas::node_text(elem, builder.source);
                let short = raw.rsplit('.').next().unwrap_or(raw).trim();
                let span = schemas::node_span(elem, builder.root_id, builder.source_len);
                builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
            }
        }
    } else {
        // Dynamic alias/import/require/use expression.
    }
}

/// Visit `case` / `cond` / `receive` / `try` blocks with scoped stab clauses.
pub(super) fn visit_clause_form<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
    form_kind: ClauseFormKind,
) where
    S: LexicalScopeServicePort,
{
    let base = builder.work_len();
    let mut forms = SpecialFormBuilder { builder };
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "arguments" => forms.builder.enqueue_ast_children_forward(child),
            "do_block" => forms.enqueue_clause_do_block_forward(child, form_kind),
            _ => {}
        }
    }
    forms.builder.reverse_work_from(base);
}

/// Visit `if` and `unless` forms with lexical scopes per `do` and `else` branch.
pub(super) fn visit_branch_form<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
) where
    S: LexicalScopeServicePort,
{
    let base = builder.work_len();
    let mut forms = SpecialFormBuilder { builder };
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "arguments" => forms.builder.enqueue_ast_children_forward(child),
            "do_block" => forms.enqueue_branch_do_block_forward(child),
            _ => {}
        }
    }
    forms.builder.reverse_work_from(base);
}

/// Visit `with` and `for` forms with sequential `<-` generator bindings.
pub(super) fn visit_generator_form<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
) where
    S: LexicalScopeServicePort,
{
    let op_id = builder.tables.ts_field_id_for(Field::Operator);
    let left_id = builder.tables.ts_field_id_for(Field::Left);
    let right_id = builder.tables.ts_field_id_for(Field::Right);
    builder.enter_scope(node);
    builder.push_step(ExWorkStep::ExitScope);
    let base = builder.work_len();
    let mut forms = SpecialFormBuilder { builder };
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "arguments" => {
                forms.enqueue_generator_arguments_forward(child, op_id, left_id, right_id);
            }
            "do_block" => forms.enqueue_generator_do_block_forward(child),
            _ => {}
        }
    }
    forms.builder.reverse_work_from(base);
}

/// Cohesive special-form helper borrowing an active `ExScopeBuilder`.
struct SpecialFormBuilder<'b, 'ast, 'a, S> {
    /// Borrowed lexical scope builder.
    builder: &'b mut ExScopeBuilder<'ast, 'a, S>,
}

impl<'ast, S> SpecialFormBuilder<'_, 'ast, '_, S>
where
    S: LexicalScopeServicePort,
{
    /// Hoist module-level `def`/`defp`/`defmacro`/`defmacrop` declarations into `EX_MOD_NS`.
    fn hoist_module_functions(&mut self, do_block: TsNode<'ast>) {
        let target_id = self.builder.tables.ts_field_id_for(Field::Target);
        let left_id = self.builder.tables.ts_field_id_for(Field::Left);
        let mut cursor = do_block.walk();
        for stmt in do_block.named_children(&mut cursor) {
            if stmt.kind() != "call" {
                continue;
            }
            let Some(target) = stmt.child_by_field_id(target_id) else {
                continue;
            };
            if target.kind() != "identifier"
                || !matches!(
                    schemas::node_text(target, self.builder.source),
                    "def" | "defp" | "defmacro" | "defmacrop" | "defguard" | "defguardp"
                )
            {
                continue;
            }
            let NamedChildMatch::Found(args) = find_named_child(stmt, "arguments") else {
                continue;
            };
            let Some(first) = args.named_child(0_u32) else {
                continue;
            };
            let head = if first.kind() == "binary_operator" {
                first.child_by_field_id(left_id).unwrap_or(first)
            } else {
                first
            };
            let name_node = match head.kind() {
                "identifier" => Some(head),
                "call" => head
                    .child_by_field_id(target_id)
                    .filter(|callee| callee.kind() == "identifier"),
                _ => None,
            };
            if let Some(ident) = name_node {
                let name = schemas::node_text(ident, self.builder.source);
                let decl_span =
                    schemas::node_span(ident, self.builder.root_id, self.builder.source_len);
                self.builder.declare(
                    EX_MOD_NS,
                    name,
                    decl_span,
                    stmt,
                    ExBindingCategory::Function,
                );
            }
        }
    }

    /// Enqueue the `arguments` child of a `def*` function definition in forward execution order.
    fn enqueue_fn_arguments_forward(
        &mut self,
        args_node: TsNode<'ast>,
        left_id: u16,
        right_id: u16,
        op_id: u16,
    ) {
        let mut arg_cur = args_node.walk();
        for (idx, arg) in args_node.named_children(&mut arg_cur).enumerate() {
            if idx == 0_usize {
                let (head, guard_node) = if arg.kind() == "binary_operator"
                    && arg
                        .child_by_field_id(op_id)
                        .is_some_and(|op| schemas::node_text(op, self.builder.source) == "when")
                {
                    (
                        arg.child_by_field_id(left_id).unwrap_or(arg),
                        arg.child_by_field_id(right_id),
                    )
                } else {
                    (arg, None)
                };
                if head.kind() == "call"
                    && let NamedChildMatch::Found(params) = find_named_child(head, "arguments")
                {
                    self.builder.push_step(ExWorkStep::Pattern {
                        node: params,
                        anchor_mode: ExPatternAnchor::SelfNode,
                        category: ExBindingCategory::Parameter,
                    });
                }
                if let Some(guard) = guard_node {
                    self.builder.push_step(ExWorkStep::Visit(guard));
                }
            } else {
                self.builder.push_step(ExWorkStep::Visit(arg));
            }
        }
    }

    /// Enqueue `stab_clause` and AST items inside an `else`/`rescue`/`catch`/`after` sub-block.
    fn enqueue_sub_clause_block_forward(&mut self, sub_block: TsNode<'ast>) {
        let mut sub_cur = sub_block.walk();
        for sub in sub_block.named_children(&mut sub_cur) {
            if sub.kind() == "stab_clause" {
                self.builder
                    .enqueue_pattern_stab_clause_forward(sub, ExBindingCategory::Variable);
            } else if self.builder.tables.is_ast(sub.kind_id()) == Flag::Raised {
                self.builder.push_step(ExWorkStep::Visit(sub));
            } else {
                // Token child.
            }
        }
    }

    /// Enqueue the `do_block` of a `case` / `cond` / `receive` / `try` special form in forward order.
    fn enqueue_clause_do_block_forward(
        &mut self,
        do_block: TsNode<'ast>,
        form_kind: ClauseFormKind,
    ) {
        let mut block_cur = do_block.walk();
        for item in do_block.named_children(&mut block_cur) {
            match item.kind() {
                "stab_clause" => match form_kind {
                    ClauseFormKind::Cond => self.builder.enqueue_cond_stab_clause_forward(item),
                    ClauseFormKind::Pattern => {
                        self.builder
                            .enqueue_pattern_stab_clause_forward(item, ExBindingCategory::Variable);
                    }
                },
                "else_block" | "rescue_block" | "catch_block" | "after_block" => {
                    self.enqueue_sub_clause_block_forward(item);
                }
                _ if self.builder.tables.is_ast(item.kind_id()) == Flag::Raised => {
                    self.builder.push_step(ExWorkStep::Visit(item));
                }
                _ => {}
            }
        }
    }

    /// Enqueue the `do_block` of an `if` / `unless` branch form with isolated `do` and `else` scopes.
    fn enqueue_branch_do_block_forward(&mut self, do_block: TsNode<'ast>) {
        self.builder.push_step(ExWorkStep::EnterScope(do_block));
        let mut block_cur = do_block.walk();
        for item in do_block.named_children(&mut block_cur) {
            if item.kind() == "else_block" {
                self.builder.push_step(ExWorkStep::EnterScope(item));
                self.builder.enqueue_ast_children_forward(item);
                self.builder.push_step(ExWorkStep::ExitScope);
            } else if self.builder.tables.is_ast(item.kind_id()) == Flag::Raised {
                self.builder.push_step(ExWorkStep::Visit(item));
            } else {
                // Token child.
            }
        }
        self.builder.push_step(ExWorkStep::ExitScope);
    }

    /// Enqueue the `arguments` of a `with` / `for` form, binding sequential `<-` generators.
    fn enqueue_generator_arguments_forward(
        &mut self,
        args_node: TsNode<'ast>,
        op_id: u16,
        left_id: u16,
        right_id: u16,
    ) {
        let mut arg_cur = args_node.walk();
        for clause in args_node.named_children(&mut arg_cur) {
            if clause.kind() == "binary_operator"
                && clause
                    .child_by_field_id(op_id)
                    .is_some_and(|op| schemas::node_text(op, self.builder.source) == "<-")
            {
                if let Some(rhs) = clause.child_by_field_id(right_id) {
                    self.builder.push_step(ExWorkStep::Visit(rhs));
                }
                if let Some(lhs) = clause.child_by_field_id(left_id) {
                    self.builder.push_step(ExWorkStep::Pattern {
                        node: lhs,
                        anchor_mode: ExPatternAnchor::Enclosing(clause),
                        category: ExBindingCategory::Generator,
                    });
                }
            } else if self.builder.tables.is_ast(clause.kind_id()) == Flag::Raised {
                self.builder.push_step(ExWorkStep::Visit(clause));
            } else {
                // Token child.
            }
        }
    }

    /// Enqueue the `do_block` of a `with` / `for` generator form in forward execution order.
    fn enqueue_generator_do_block_forward(&mut self, do_block: TsNode<'ast>) {
        let mut block_cur = do_block.walk();
        for item in do_block.named_children(&mut block_cur) {
            if item.kind() == "else_block" {
                self.enqueue_sub_clause_block_forward(item);
            } else if self.builder.tables.is_ast(item.kind_id()) == Flag::Raised {
                self.builder.push_step(ExWorkStep::Visit(item));
            } else {
                // Token child.
            }
        }
    }
}
