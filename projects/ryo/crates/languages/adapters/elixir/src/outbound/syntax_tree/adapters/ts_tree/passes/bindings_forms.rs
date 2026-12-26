//! Elixir special-form lexical scope handlers (`defmodule`, `def`, `alias`, `case`, `cond`, `with`, `for`).

use super::super::schemas;
use super::bindings::{EX_MOD_NS, ExBindingCategory, ExPatternAnchor, ExScopeBuilder};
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

/// Visit `defmodule` / `defprotocol` / `defimpl` with its own module scope.
pub(super) fn visit_module_def<'ast, S>(builder: &mut ExScopeBuilder<'ast, '_, S>, node: TsNode<'ast>)
where
    S: LexicalScopeServicePort,
{
    builder.with_scope(node, |this| {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            if child.kind() == "do_block" {
                hoist_module_functions(this, child);
            }
        }
        this.visit_children(node);
    });
}

/// Hoist module-level `def`/`defp`/`defmacro`/`defmacrop` declarations into `EX_MOD_NS`.
fn hoist_module_functions<'ast, S>(builder: &mut ExScopeBuilder<'ast, '_, S>, do_block: TsNode<'ast>)
where
    S: LexicalScopeServicePort,
{
    let target_id = builder.tables.ts_field_id_for(Field::Target);
    let left_id = builder.tables.ts_field_id_for(Field::Left);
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
                schemas::node_text(target, builder.source),
                "def" | "defp" | "defmacro" | "defmacrop" | "defguard" | "defguardp"
            )
        {
            continue;
        }
        let mut arg_cur = stmt.walk();
        let Some(args) = stmt
            .named_children(&mut arg_cur)
            .find(|child| child.kind() == "arguments")
        else {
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
            let name = schemas::node_text(ident, builder.source);
            let decl_span = schemas::node_span(ident, builder.source_len);
            builder.declare(EX_MOD_NS, name, decl_span, stmt, ExBindingCategory::Function);
        }
    }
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
    builder.with_scope(node, |this| {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match child.kind() {
                "arguments" => {
                    let mut arg_cur = child.walk();
                    for (idx, arg) in child.named_children(&mut arg_cur).enumerate() {
                        if idx == 0_usize {
                            let (head, guard_node) = if arg.kind() == "binary_operator"
                                && arg
                                    .child_by_field_id(op_id)
                                    .is_some_and(|op| schemas::node_text(op, this.source) == "when")
                            {
                                (
                                    arg.child_by_field_id(left_id).unwrap_or(arg),
                                    arg.child_by_field_id(right_id),
                                )
                            } else {
                                (arg, None)
                            };
                            if head.kind() == "call" {
                                let mut head_cur = head.walk();
                                if let Some(params) = head
                                    .named_children(&mut head_cur)
                                    .find(|sub| sub.kind() == "arguments")
                                {
                                    this.declare_pattern(
                                        params,
                                        ExPatternAnchor::SelfNode,
                                        ExBindingCategory::Parameter,
                                    );
                                }
                            }
                            if let Some(guard) = guard_node {
                                this.visit(guard);
                            }
                        } else {
                            this.visit(arg);
                        }
                    }
                }
                "do_block" => this.visit_children(child),
                _ => {}
            }
        }
    });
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
    let mut cursor = node.walk();
    let Some(args) = node
        .named_children(&mut cursor)
        .find(|child| child.kind() == "arguments")
    else {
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
        let span = schemas::node_span(as_node, builder.source_len);
        builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
        return;
    }

    if first.kind() == "alias" {
        let raw = schemas::node_text(first, builder.source);
        let short = raw.rsplit('.').next().unwrap_or(raw).trim();
        let span = schemas::node_span(first, builder.source_len);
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
                let span = schemas::node_span(elem, builder.source_len);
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
    is_cond: Flag,
) where
    S: LexicalScopeServicePort,
{
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "arguments" => builder.visit_children(child),
            "do_block" => {
                let mut block_cur = child.walk();
                for item in child.named_children(&mut block_cur) {
                    match item.kind() {
                        "stab_clause" => {
                            if is_cond == Flag::Raised {
                                builder.visit_cond_stab_clause(item);
                            } else {
                                builder.visit_pattern_stab_clause(
                                    item,
                                    ExBindingCategory::Variable,
                                );
                            }
                        }
                        "else_block" | "rescue_block" | "catch_block" | "after_block" => {
                            let mut sub_cur = item.walk();
                            for sub in item.named_children(&mut sub_cur) {
                                if sub.kind() == "stab_clause" {
                                    builder.visit_pattern_stab_clause(
                                        sub,
                                        ExBindingCategory::Variable,
                                    );
                                } else if builder.tables.is_ast(sub.kind_id()) == Flag::Raised {
                                    builder.visit(sub);
                                } else {
                                    // Token child.
                                }
                            }
                        }
                        _ if builder.tables.is_ast(item.kind_id()) == Flag::Raised => {
                            builder.visit(item);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

/// Visit `if` and `unless` forms with lexical scopes per `do` and `else` branch.
pub(super) fn visit_branch_form<'ast, S>(
    builder: &mut ExScopeBuilder<'ast, '_, S>,
    node: TsNode<'ast>,
) where
    S: LexicalScopeServicePort,
{
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        match child.kind() {
            "arguments" => builder.visit_children(child),
            "do_block" => {
                builder.with_scope(child, |this| {
                    let mut block_cur = child.walk();
                    for item in child.named_children(&mut block_cur) {
                        if item.kind() == "else_block" {
                            this.with_scope(item, |branch| branch.visit_children(item));
                        } else if this.tables.is_ast(item.kind_id()) == Flag::Raised {
                            this.visit(item);
                        } else {
                            // Token child.
                        }
                    }
                });
            }
            _ => {}
        }
    }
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
    builder.with_scope(node, |this| {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            match child.kind() {
                "arguments" => {
                    let mut arg_cur = child.walk();
                    for clause in child.named_children(&mut arg_cur) {
                        if clause.kind() == "binary_operator"
                            && clause
                                .child_by_field_id(op_id)
                                .is_some_and(|op| schemas::node_text(op, this.source) == "<-")
                        {
                            if let Some(rhs) = clause.child_by_field_id(right_id) {
                                this.visit(rhs);
                            }
                            if let Some(lhs) = clause.child_by_field_id(left_id) {
                                this.declare_pattern(
                                    lhs,
                                    ExPatternAnchor::Enclosing(clause),
                                    ExBindingCategory::Generator,
                                );
                            }
                        } else if this.tables.is_ast(clause.kind_id()) == Flag::Raised {
                            this.visit(clause);
                        } else {
                            // Token child.
                        }
                    }
                }
                "do_block" => {
                    let mut block_cur = child.walk();
                    for item in child.named_children(&mut block_cur) {
                        if item.kind() == "else_block" {
                            let mut sub_cur = item.walk();
                            for sub in item.named_children(&mut sub_cur) {
                                if sub.kind() == "stab_clause" {
                                    this.visit_pattern_stab_clause(
                                        sub,
                                        ExBindingCategory::Variable,
                                    );
                                } else if this.tables.is_ast(sub.kind_id()) == Flag::Raised {
                                    this.visit(sub);
                                } else {
                                    // Token child.
                                }
                            }
                        } else if this.tables.is_ast(item.kind_id()) == Flag::Raised {
                            this.visit(item);
                        } else {
                            // Token child.
                        }
                    }
                }
                _ => {}
            }
        }
    });
}
