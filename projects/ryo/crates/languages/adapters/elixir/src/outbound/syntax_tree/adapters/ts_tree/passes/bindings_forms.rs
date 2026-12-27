//! Elixir special-form lexical scope handlers (`defmodule`, `def`, `alias`, `case`, `cond`, `with`, `for`).

use super::super::schemas;
use super::super::types::{ExNode, NodeSlot};
use super::bindings::{EX_MOD_NS, ExBindingCategory, ExPatternAnchor, ExScopeBuilder, ExWorkStep};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Closed result of inspecting an `as:` alias option in a directive call.
enum ExAliasOverride {
    /// No `as:` option supplied.
    Absent,
    /// Explicit `as: Alias` AST node.
    Alias(ExNode),
}

/// Whether a clause special form evaluates boolean conditions (`cond`) or patterns (`case`/`receive`/`try`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClauseFormKind {
    /// Condition-based `cond` clauses.
    Cond,
    /// Pattern-matching `case` / `receive` / `try` clauses.
    Pattern,
}

/// Visit `defmodule` / `defprotocol` / `defimpl` with its own module scope.
pub(super) fn visit_module_def<S>(builder: &mut ExScopeBuilder<'_, S>, node: ExNode)
where
    S: LexicalScopeServicePort,
{
    builder.enter_scope(node);
    if let NodeSlot::Present(do_block) =
        schemas::child_by_kind(builder.nodes, node, ElixirNodeKind::DoBlock)
    {
        hoist_module_functions(builder, do_block);
    }
    builder.push_step(ExWorkStep::ExitScope);
    builder.push_ast_children(node);
}

/// Visit `def` / `defp` / `defmacro` / `defmacrop` / `defguard` / `defguardp`.
pub(super) fn visit_function_def<S>(builder: &mut ExScopeBuilder<'_, S>, node: ExNode)
where
    S: LexicalScopeServicePort,
{
    builder.enter_scope(node);
    builder.push_step(ExWorkStep::ExitScope);
    let base = builder.work_len();
    let Some(&flat) = builder.nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let mut child = node.0.saturating_add(1_u32);
    while child < end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::Arguments {
            enqueue_fn_arguments_forward(builder, ExNode(child));
        } else if cflat.kind() == ElixirNodeKind::DoBlock {
            builder.enqueue_ast_children_forward(ExNode(child));
        } else {
            // Non-argument, non-do-block child.
        }
        child = u32::from(cflat.subtree_end());
    }
    builder.reverse_work_from(base);
}

/// Visit `alias` / `import` / `require` / `use` and record module alias bindings in `EX_MOD_NS`.
pub(super) fn visit_directive_call<S>(builder: &mut ExScopeBuilder<'_, S>, node: ExNode)
where
    S: LexicalScopeServicePort,
{
    let NodeSlot::Present(args) =
        schemas::child_by_kind(builder.nodes, node, ElixirNodeKind::Arguments)
    else {
        return;
    };
    let Some(&aflat) = builder.nodes.get(schemas::u32_to_usize(args.0)) else {
        return;
    };
    let NodeSlot::Present(first) = schemas::first_child(builder.nodes, args) else {
        return;
    };
    let Some(&fflat) = builder.nodes.get(schemas::u32_to_usize(first.0)) else {
        return;
    };

    let mut alias_override = ExAliasOverride::Absent;
    if fflat.subtree_end() < aflat.subtree_end() {
        let second = ExNode(u32::from(fflat.subtree_end()));
        if let Some(&sflat) = builder.nodes.get(schemas::u32_to_usize(second.0))
            && sflat.kind() == ElixirNodeKind::Keywords
        {
            let s_end = u32::from(sflat.subtree_end());
            let mut p_idx = second.0.saturating_add(1_u32);
            while p_idx < s_end {
                let Some(&pflat) = builder.nodes.get(schemas::u32_to_usize(p_idx)) else {
                    break;
                };
                if pflat.kind() == ElixirNodeKind::Pair
                    && let NodeSlot::Present(key_node) =
                        schemas::child_by_field(builder.nodes, ExNode(p_idx), ElixirField::Key)
                    && schemas::node_text(builder.nodes, key_node, builder.source)
                        .trim_end()
                        .strip_suffix(':')
                        == Some("as")
                    && let NodeSlot::Present(val_node) =
                        schemas::child_by_field(builder.nodes, ExNode(p_idx), ElixirField::Value)
                    && let Some(&vflat) = builder.nodes.get(schemas::u32_to_usize(val_node.0))
                    && vflat.kind() == ElixirNodeKind::Alias
                {
                    alias_override = ExAliasOverride::Alias(val_node);
                }
                p_idx = u32::from(pflat.subtree_end());
            }
        }
    }

    if let ExAliasOverride::Alias(as_node) = alias_override {
        let short = schemas::node_text(builder.nodes, as_node, builder.source);
        let span = schemas::node_span(builder.nodes, as_node);
        builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
        return;
    }

    if fflat.kind() == ElixirNodeKind::Alias {
        let raw = schemas::flat_text(fflat, builder.source);
        let short = raw.rsplit('.').next().unwrap_or(raw).trim();
        let span = schemas::flat_span(fflat);
        builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
        return;
    }
    if fflat.kind() == ElixirNodeKind::Dot
        && let NodeSlot::Present(right) =
            schemas::child_by_field(builder.nodes, first, ElixirField::Right)
        && let Some(&rflat) = builder.nodes.get(schemas::u32_to_usize(right.0))
        && rflat.kind() == ElixirNodeKind::Tuple
    {
        let r_end = u32::from(rflat.subtree_end());
        let mut elem_idx = right.0.saturating_add(1_u32);
        while elem_idx < r_end {
            let Some(&eflat) = builder.nodes.get(schemas::u32_to_usize(elem_idx)) else {
                break;
            };
            if eflat.kind() == ElixirNodeKind::Alias {
                let raw = schemas::flat_text(eflat, builder.source);
                let short = raw.rsplit('.').next().unwrap_or(raw).trim();
                let span = schemas::flat_span(eflat);
                builder.declare(EX_MOD_NS, short, span, node, ExBindingCategory::Alias);
            }
            elem_idx = u32::from(eflat.subtree_end());
        }
    }
}

/// Visit `case` / `cond` / `receive` / `try` blocks with scoped stab clauses.
pub(super) fn visit_clause_form<S>(
    builder: &mut ExScopeBuilder<'_, S>,
    node: ExNode,
    form_kind: ClauseFormKind,
) where
    S: LexicalScopeServicePort,
{
    let Some(&flat) = builder.nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let base = builder.work_len();
    let mut child = node.0.saturating_add(1_u32);
    while child < end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::Arguments {
            builder.enqueue_ast_children_forward(ExNode(child));
        } else if cflat.kind() == ElixirNodeKind::DoBlock {
            enqueue_clause_do_block_forward(builder, ExNode(child), form_kind);
        } else {
            // Non-argument, non-do-block child.
        }
        child = u32::from(cflat.subtree_end());
    }
    builder.reverse_work_from(base);
}

/// Visit `if` and `unless` forms with lexical scopes per `do` and `else` branch.
pub(super) fn visit_branch_form<S>(builder: &mut ExScopeBuilder<'_, S>, node: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&flat) = builder.nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let base = builder.work_len();
    let mut child = node.0.saturating_add(1_u32);
    while child < end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::Arguments {
            builder.enqueue_ast_children_forward(ExNode(child));
        } else if cflat.kind() == ElixirNodeKind::DoBlock {
            enqueue_branch_do_block_forward(builder, ExNode(child));
        } else {
            // Non-argument, non-do-block child.
        }
        child = u32::from(cflat.subtree_end());
    }
    builder.reverse_work_from(base);
}

/// Visit `with` and `for` forms with sequential `<-` generator bindings.
pub(super) fn visit_generator_form<S>(builder: &mut ExScopeBuilder<'_, S>, node: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&flat) = builder.nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    builder.enter_scope(node);
    builder.push_step(ExWorkStep::ExitScope);
    let base = builder.work_len();
    let mut child = node.0.saturating_add(1_u32);
    while child < end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::Arguments {
            enqueue_generator_arguments_forward(builder, ExNode(child));
        } else if cflat.kind() == ElixirNodeKind::DoBlock {
            enqueue_generator_do_block_forward(builder, ExNode(child));
        } else {
            // Non-argument, non-do-block child.
        }
        child = u32::from(cflat.subtree_end());
    }
    builder.reverse_work_from(base);
}

/// Hoist module-level `def`/`defp`/`defmacro`/`defmacrop` declarations into `EX_MOD_NS`.
fn hoist_module_functions<S>(builder: &mut ExScopeBuilder<'_, S>, do_block: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&dflat) = builder.nodes.get(schemas::u32_to_usize(do_block.0)) else {
        return;
    };
    let d_end = u32::from(dflat.subtree_end());
    let mut stmt_idx = do_block.0.saturating_add(1_u32);
    while stmt_idx < d_end {
        let Some(&sflat) = builder.nodes.get(schemas::u32_to_usize(stmt_idx)) else {
            break;
        };
        let stmt = ExNode(stmt_idx);
        stmt_idx = u32::from(sflat.subtree_end());
        if sflat.kind() != ElixirNodeKind::Call {
            continue;
        }
        let NodeSlot::Present(target) =
            schemas::child_by_field(builder.nodes, stmt, ElixirField::Target)
        else {
            continue;
        };
        let Some(&tflat) = builder.nodes.get(schemas::u32_to_usize(target.0)) else {
            continue;
        };
        if tflat.kind() != ElixirNodeKind::Identifier
            || !matches!(
                schemas::flat_text(tflat, builder.source),
                "def" | "defp" | "defmacro" | "defmacrop" | "defguard" | "defguardp"
            )
        {
            continue;
        }
        let NodeSlot::Present(args) =
            schemas::child_by_kind(builder.nodes, stmt, ElixirNodeKind::Arguments)
        else {
            continue;
        };
        let NodeSlot::Present(first) = schemas::first_child(builder.nodes, args) else {
            continue;
        };
        let Some(&fflat) = builder.nodes.get(schemas::u32_to_usize(first.0)) else {
            continue;
        };
        let head = if fflat.kind() == ElixirNodeKind::BinaryOperator {
            match schemas::child_by_field(builder.nodes, first, ElixirField::Left) {
                NodeSlot::Present(left) => left,
                NodeSlot::Absent => first,
            }
        } else {
            first
        };
        let Some(&hflat) = builder.nodes.get(schemas::u32_to_usize(head.0)) else {
            continue;
        };
        let name_node = if hflat.kind() == ElixirNodeKind::Identifier {
            NodeSlot::Present(head)
        } else if hflat.kind() == ElixirNodeKind::Call {
            match schemas::child_by_field(builder.nodes, head, ElixirField::Target) {
                NodeSlot::Present(callee)
                    if builder
                        .nodes
                        .get(schemas::u32_to_usize(callee.0))
                        .is_some_and(|cflat| cflat.kind() == ElixirNodeKind::Identifier) =>
                {
                    NodeSlot::Present(callee)
                }
                NodeSlot::Present(_) | NodeSlot::Absent => NodeSlot::Absent,
            }
        } else {
            NodeSlot::Absent
        };
        if let NodeSlot::Present(ident) = name_node {
            let name = schemas::node_text(builder.nodes, ident, builder.source);
            let decl_span = schemas::node_span(builder.nodes, ident);
            builder.declare(
                EX_MOD_NS,
                name,
                decl_span,
                stmt,
                ExBindingCategory::Function,
            );
        }
    }
}

/// Enqueue the `Arguments` child of a `def*` function definition in forward execution order.
fn enqueue_fn_arguments_forward<S>(builder: &mut ExScopeBuilder<'_, S>, args_node: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&aflat) = builder.nodes.get(schemas::u32_to_usize(args_node.0)) else {
        return;
    };
    let a_end = u32::from(aflat.subtree_end());
    let mut idx = 0_usize;
    let mut arg_idx = args_node.0.saturating_add(1_u32);
    while arg_idx < a_end {
        let Some(&arg_flat) = builder.nodes.get(schemas::u32_to_usize(arg_idx)) else {
            break;
        };
        let arg = ExNode(arg_idx);
        if idx == 0_usize {
            let (head, guard_slot) = if arg_flat.kind() == ElixirNodeKind::BinaryOperator
                && schemas::node_op(builder.operators, arg) == ElixirOperator::When
            {
                let left = match schemas::child_by_field(builder.nodes, arg, ElixirField::Left) {
                    NodeSlot::Present(lhs) => lhs,
                    NodeSlot::Absent => arg,
                };
                (
                    left,
                    schemas::child_by_field(builder.nodes, arg, ElixirField::Right),
                )
            } else {
                (arg, NodeSlot::Absent)
            };
            if let Some(&hflat) = builder.nodes.get(schemas::u32_to_usize(head.0))
                && hflat.kind() == ElixirNodeKind::Call
                && let NodeSlot::Present(params) =
                    schemas::child_by_kind(builder.nodes, head, ElixirNodeKind::Arguments)
            {
                builder.push_step(ExWorkStep::Pattern {
                    node: params,
                    anchor_mode: ExPatternAnchor::SelfNode,
                    category: ExBindingCategory::Parameter,
                });
            }
            if let NodeSlot::Present(guard) = guard_slot {
                builder.push_step(ExWorkStep::Visit(guard));
            }
        } else {
            builder.push_step(ExWorkStep::Visit(arg));
        }
        idx = idx.saturating_add(1_usize);
        arg_idx = u32::from(arg_flat.subtree_end());
    }
}

/// Enqueue `StabClause` and AST items inside an `else`/`rescue`/`catch`/`after` sub-block.
fn enqueue_sub_clause_block_forward<S>(builder: &mut ExScopeBuilder<'_, S>, sub_block: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&sflat) = builder.nodes.get(schemas::u32_to_usize(sub_block.0)) else {
        return;
    };
    let s_end = u32::from(sflat.subtree_end());
    let mut child = sub_block.0.saturating_add(1_u32);
    while child < s_end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::StabClause {
            builder.enqueue_pattern_stab_clause_forward(ExNode(child), ExBindingCategory::Variable);
        } else {
            builder.push_step(ExWorkStep::Visit(ExNode(child)));
        }
        child = u32::from(cflat.subtree_end());
    }
}

/// Enqueue the `DoBlock` of a `case` / `cond` / `receive` / `try` special form in forward order.
fn enqueue_clause_do_block_forward<S>(
    builder: &mut ExScopeBuilder<'_, S>,
    do_block: ExNode,
    form_kind: ClauseFormKind,
) where
    S: LexicalScopeServicePort,
{
    let Some(&dflat) = builder.nodes.get(schemas::u32_to_usize(do_block.0)) else {
        return;
    };
    let d_end = u32::from(dflat.subtree_end());
    let mut child = do_block.0.saturating_add(1_u32);
    while child < d_end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::StabClause {
            match form_kind {
                ClauseFormKind::Cond => builder.enqueue_cond_stab_clause_forward(ExNode(child)),
                ClauseFormKind::Pattern => {
                    builder.enqueue_pattern_stab_clause_forward(
                        ExNode(child),
                        ExBindingCategory::Variable,
                    );
                }
            }
        } else if matches!(
            cflat.kind(),
            ElixirNodeKind::ElseBlock
                | ElixirNodeKind::RescueBlock
                | ElixirNodeKind::CatchBlock
                | ElixirNodeKind::AfterBlock
        ) {
            enqueue_sub_clause_block_forward(builder, ExNode(child));
        } else {
            builder.push_step(ExWorkStep::Visit(ExNode(child)));
        }
        child = u32::from(cflat.subtree_end());
    }
}

/// Enqueue the `DoBlock` of an `if` / `unless` branch form with isolated `do` and `else` scopes.
fn enqueue_branch_do_block_forward<S>(builder: &mut ExScopeBuilder<'_, S>, do_block: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&dflat) = builder.nodes.get(schemas::u32_to_usize(do_block.0)) else {
        return;
    };
    let d_end = u32::from(dflat.subtree_end());
    builder.push_step(ExWorkStep::EnterScope(do_block));
    let mut child = do_block.0.saturating_add(1_u32);
    while child < d_end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::ElseBlock {
            builder.push_step(ExWorkStep::EnterScope(ExNode(child)));
            builder.enqueue_ast_children_forward(ExNode(child));
            builder.push_step(ExWorkStep::ExitScope);
        } else {
            builder.push_step(ExWorkStep::Visit(ExNode(child)));
        }
        child = u32::from(cflat.subtree_end());
    }
    builder.push_step(ExWorkStep::ExitScope);
}

/// Enqueue the `Arguments` of a `with` / `for` form, binding sequential `<-` generators.
fn enqueue_generator_arguments_forward<S>(builder: &mut ExScopeBuilder<'_, S>, args_node: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&aflat) = builder.nodes.get(schemas::u32_to_usize(args_node.0)) else {
        return;
    };
    let a_end = u32::from(aflat.subtree_end());
    let mut clause_idx = args_node.0.saturating_add(1_u32);
    while clause_idx < a_end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(clause_idx)) else {
            break;
        };
        let clause = ExNode(clause_idx);
        if cflat.kind() == ElixirNodeKind::BinaryOperator
            && schemas::node_op(builder.operators, clause) == ElixirOperator::LeftArrow
        {
            if let NodeSlot::Present(rhs) =
                schemas::child_by_field(builder.nodes, clause, ElixirField::Right)
            {
                builder.push_step(ExWorkStep::Visit(rhs));
            }
            if let NodeSlot::Present(lhs) =
                schemas::child_by_field(builder.nodes, clause, ElixirField::Left)
            {
                builder.push_step(ExWorkStep::Pattern {
                    node: lhs,
                    anchor_mode: ExPatternAnchor::Enclosing(clause),
                    category: ExBindingCategory::Generator,
                });
            }
        } else {
            builder.push_step(ExWorkStep::Visit(clause));
        }
        clause_idx = u32::from(cflat.subtree_end());
    }
}

/// Enqueue the `DoBlock` of a `with` / `for` generator form in forward execution order.
fn enqueue_generator_do_block_forward<S>(builder: &mut ExScopeBuilder<'_, S>, do_block: ExNode)
where
    S: LexicalScopeServicePort,
{
    let Some(&dflat) = builder.nodes.get(schemas::u32_to_usize(do_block.0)) else {
        return;
    };
    let d_end = u32::from(dflat.subtree_end());
    let mut child = do_block.0.saturating_add(1_u32);
    while child < d_end {
        let Some(&cflat) = builder.nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::ElseBlock {
            enqueue_sub_clause_block_forward(builder, ExNode(child));
        } else {
            builder.push_step(ExWorkStep::Visit(ExNode(child)));
        }
        child = u32::from(cflat.subtree_end());
    }
}
