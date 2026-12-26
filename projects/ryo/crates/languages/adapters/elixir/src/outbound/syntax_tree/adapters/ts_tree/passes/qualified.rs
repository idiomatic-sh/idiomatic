//! Lazy per-file Elixir alias-resolution and `Kernel` table for `SyntaxProperty::QualifiedName`.

use super::super::constants::{KERNEL_EXPORTS, KERNEL_MODULE};
use super::super::schemas;
use super::super::types::{ExGrammarTables, ExQualifiedText, ExSourceText, ExSpanKey};
use crate::domain::labels::types::Field;
use ryo_language::{Flag, Offset};
use std::collections::{HashMap, HashSet};
use tree_sitter::{Node as TsNode, Tree};

/// Lexical alias resolution environment stacked per Elixir scope.
struct AliasEnv {
    /// Stack of alias maps (`short_name -> canonical_module_name`).
    alias_frames: Vec<HashMap<Box<str>, Box<str>>>,
    /// Stack of locally bound variable/function names shadowing `Kernel`.
    local_frames: Vec<HashSet<Box<str>>>,
    /// Stack of enclosing module full names for `__MODULE__` expansion.
    module_stack: Vec<Box<str>>,
}

impl AliasEnv {
    /// Create a root alias environment.
    fn new() -> Self {
        Self {
            alias_frames: vec![HashMap::new()],
            local_frames: vec![HashSet::new()],
            module_stack: Vec::new(),
        }
    }

    /// Push a new lexical scope frame.
    fn push_frame(&mut self) {
        self.alias_frames.push(HashMap::new());
        self.local_frames.push(HashSet::new());
    }

    /// Pop the innermost lexical scope frame.
    fn pop_frame(&mut self) {
        if self.alias_frames.len() > 1_usize {
            drop(self.alias_frames.pop());
            drop(self.local_frames.pop());
        }
    }

    /// Record a module alias `short -> full` in the active frame.
    fn add_alias(&mut self, short: &str, full: &str) {
        if let Some(frame) = self.alias_frames.last_mut() {
            drop(frame.insert(short.into(), full.into()));
        }
    }

    /// Record a local identifier binding in the active frame.
    fn add_local(&mut self, name: &str) {
        if let Some(frame) = self.local_frames.last_mut() {
            frame.extend([Box::from(name)]);
        }
    }

    /// Whether `name` is shadowed by any active local binding.
    fn is_local(&self, name: &str) -> Flag {
        for frame in self.local_frames.iter().rev() {
            if frame.contains(name) {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }

    /// Resolve an Elixir module alias string (e.g. `Bar.Baz`) through active `alias` frames.
    fn resolve_alias(&self, raw: &str) -> String {
        let has_ws = raw.bytes().any(|byte| byte.is_ascii_whitespace());
        let cleaned = if has_ws {
            std::borrow::Cow::Owned(raw.chars().filter(|ch| !ch.is_whitespace()).collect())
        } else {
            std::borrow::Cow::Borrowed(raw)
        };
        if let Some(explicit) = cleaned.strip_prefix("Elixir.") {
            return explicit.to_owned();
        }
        let mut parts = cleaned.splitn(2_usize, '.');
        let first = parts.next().unwrap_or_default();
        let rest = parts.next();
        for frame in self.alias_frames.iter().rev() {
            if let Some(target) = frame.get(first) {
                return match rest {
                    Some(suffix) => format!("{target}.{suffix}"),
                    None => target.as_ref().to_owned(),
                };
            }
        }
        cleaned.into_owned()
    }

    /// Current enclosing module full name, if inside `defmodule` / `defprotocol`.
    fn current_module(&self) -> ModuleName<'_> {
        match self.module_stack.last() {
            Some(name) => ModuleName::Present(name.as_ref()),
            None => ModuleName::Absent,
        }
    }
}

/// Closed enclosing-module lookup.
enum ModuleName<'a> {
    /// Outside any module definition.
    Absent,
    /// Inside this canonical module name.
    Present(&'a str),
}

/// Extract the last dot-separated segment of a module name (default alias target).
fn last_segment(module_name: &str) -> &str {
    module_name.rsplit('.').next().unwrap_or(module_name)
}

/// Closed result of inspecting an `alias ..., as: Name` keyword option.
enum ExAsOption<'ast> {
    /// No `as:` alias option was supplied.
    Absent,
    /// Explicit `as: Target` alias spelling.
    Alias(&'ast str),
}

/// Extract the `as:` alias override from a `keywords` AST node, if present.
fn extract_as_option<'ast>(
    keywords_node: TsNode<'ast>,
    source: ExSourceText<'ast>,
    tables: &ExGrammarTables,
) -> ExAsOption<'ast> {
    let key_id = tables.ts_field_id_for(Field::Key);
    let val_id = tables.ts_field_id_for(Field::Value);
    let mut cursor = keywords_node.walk();
    for pair in keywords_node.named_children(&mut cursor) {
        if pair.kind() != "pair" {
            continue;
        }
        let Some(key_node) = pair.child_by_field_id(key_id) else {
            continue;
        };
        let key_text = schemas::node_text(key_node, source)
            .trim_end()
            .strip_suffix(':')
            .unwrap_or_default();
        if key_text == "as"
            && let Some(val_node) = pair.child_by_field_id(val_id)
            && val_node.kind() == "alias"
        {
            return ExAsOption::Alias(schemas::node_text(val_node, source));
        }
    }
    ExAsOption::Absent
}

/// Resolve a module prefix expression (`alias`, `__MODULE__`, or `dot` of `__MODULE__`).
fn resolve_module_expr(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    env: &AliasEnv,
) -> String {
    match node.kind() {
        "alias" => env.resolve_alias(schemas::node_text(node, source)),
        "identifier" => {
            if schemas::node_text(node, source) == "__MODULE__"
                && let ModuleName::Present(cur) = env.current_module()
            {
                return cur.to_owned();
            }
            String::new()
        }
        "dot" => {
            let left_id = tables.ts_field_id_for(Field::Left);
            let right_id = tables.ts_field_id_for(Field::Right);
            if let (Some(left), Some(right)) = (
                node.child_by_field_id(left_id),
                node.child_by_field_id(right_id),
            ) {
                let prefix = resolve_module_expr(left, source, tables, env);
                if !prefix.is_empty() && right.kind() == "alias" {
                    let right_clean: String = schemas::node_text(right, source)
                        .chars()
                        .filter(|ch| !ch.is_whitespace())
                        .collect();
                    return format!("{prefix}.{right_clean}");
                }
            }
            String::new()
        }
        _ => String::new(),
    }
}

/// Process an `alias ...` directive call and update `env`.
fn apply_alias_call(
    call_node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    env: &mut AliasEnv,
) {
    let mut cursor = call_node.walk();
    let Some(args_node) = call_node
        .named_children(&mut cursor)
        .find(|child| child.kind() == "arguments")
    else {
        return;
    };
    let mut arg_cursor = args_node.walk();
    let args: Vec<TsNode<'_>> = args_node
        .named_children(&mut arg_cursor)
        .filter(|child| tables.is_ast(child.kind_id()) == Flag::Raised)
        .collect();
    let Some(&first) = args.first() else {
        return;
    };
    let as_opt = match args.get(1_usize) {
        Some(&node) if node.kind() == "keywords" => extract_as_option(node, source, tables),
        _ => ExAsOption::Absent,
    };

    if first.kind() == "dot" {
        let left_id = tables.ts_field_id_for(Field::Left);
        let right_id = tables.ts_field_id_for(Field::Right);
        if let (Some(left), Some(right)) = (
            first.child_by_field_id(left_id),
            first.child_by_field_id(right_id),
        ) && right.kind() == "tuple"
        {
            let prefix = resolve_module_expr(left, source, tables, env);
            if !prefix.is_empty() {
                let mut tup_cursor = right.walk();
                for elem in right.named_children(&mut tup_cursor) {
                    if elem.kind() == "alias" {
                        let suffix: String = schemas::node_text(elem, source)
                            .chars()
                            .filter(|ch| !ch.is_whitespace())
                            .collect();
                        let full = format!("{prefix}.{suffix}");
                        env.add_alias(last_segment(&full), &full);
                    }
                }
            }
            return;
        }
    }

    let full = resolve_module_expr(first, source, tables, env);
    if !full.is_empty() {
        let short = match as_opt {
            ExAsOption::Alias(name) => name,
            ExAsOption::Absent => last_segment(&full),
        };
        env.add_alias(short, &full);
    }
}

/// Resolve scope-aware `SyntaxProperty::QualifiedName` for Elixir `alias`, `dot`, `call`, and `identifier` nodes.
pub(in super::super) fn collect_qualified_names(
    tree: &Tree,
    source: ExSourceText<'_>,
    source_len: Offset,
    tables: &ExGrammarTables,
) -> HashMap<ExSpanKey, ExQualifiedText> {
    let mut env = AliasEnv::new();
    let mut out = HashMap::new();
    walk_qualify(tree.root_node(), source, source_len, tables, &mut env, &mut out);
    out
}

/// Resolve a `dot` node (`Mod.fun` or `:erlang.fun`) to its canonical qualified name, if static.
fn resolve_dot(
    dot_node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    env: &AliasEnv,
) -> String {
    let left_id = tables.ts_field_id_for(Field::Left);
    let right_id = tables.ts_field_id_for(Field::Right);
    let (Some(left), Some(right)) = (
        dot_node.child_by_field_id(left_id),
        dot_node.child_by_field_id(right_id),
    ) else {
        return String::new();
    };
    if !matches!(right.kind(), "identifier" | "operator_identifier" | "alias") {
        return String::new();
    }
    let right_text = schemas::node_text(right, source);
    match left.kind() {
        "alias" | "dot" | "identifier" => {
            let mod_name = resolve_module_expr(left, source, tables, env);
            if mod_name.is_empty() {
                String::new()
            } else {
                format!("{mod_name}.{right_text}")
            }
        }
        "atom" => {
            let mod_atom = schemas::node_text(left, source);
            format!("{mod_atom}.{right_text}")
        }
        _ => String::new(),
    }
}

/// Collect top-level `def`/`defp`/`defmacro`/`defmacrop` names in a `do_block` to shadow `Kernel`.
fn hoist_module_defs(
    do_block: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    env: &mut AliasEnv,
) {
    let target_id = tables.ts_field_id_for(Field::Target);
    let left_id = tables.ts_field_id_for(Field::Left);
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
                schemas::node_text(target, source),
                "def" | "defp" | "defmacro" | "defmacrop" | "defguard" | "defguardp"
            )
        {
            continue;
        }
        let mut arg_cur = stmt.walk();
        if let Some(args) = stmt
            .named_children(&mut arg_cur)
            .find(|child| child.kind() == "arguments")
            && let Some(first) = args.named_child(0_u32)
        {
            let head = if first.kind() == "binary_operator" {
                first.child_by_field_id(left_id).unwrap_or(first)
            } else {
                first
            };
            match head.kind() {
                "identifier" => env.add_local(schemas::node_text(head, source)),
                "call" => {
                    if let Some(fn_name) = head.child_by_field_id(target_id)
                        && fn_name.kind() == "identifier"
                    {
                        env.add_local(schemas::node_text(fn_name, source));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Walk `node` in lexical order, resolving aliases and `Kernel` qualified names.
fn walk_qualify(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    source_len: Offset,
    tables: &ExGrammarTables,
    env: &mut AliasEnv,
    out: &mut HashMap<ExSpanKey, ExQualifiedText>,
) {
    let kind = node.kind();
    let span = ExSpanKey::from(schemas::node_span(node, source_len));

    if kind == "alias" {
        let resolved = env.resolve_alias(schemas::node_text(node, source));
        if !resolved.is_empty() {
            drop(out.insert(span, ExQualifiedText(resolved.into_boxed_str())));
        }
        return;
    }

    if kind == "dot" {
        let resolved = resolve_dot(node, source, tables, env);
        if !resolved.is_empty() {
            drop(out.insert(span, ExQualifiedText(resolved.into_boxed_str())));
        }
        walk_children(node, source, source_len, tables, env, out);
        return;
    }

    if kind == "call" {
        let target_id = tables.ts_field_id_for(Field::Target);
        if let Some(target) = node.child_by_field_id(target_id) {
            match target.kind() {
                "dot" => {
                    let resolved = resolve_dot(target, source, tables, env);
                    if !resolved.is_empty() {
                        drop(out.insert(span, ExQualifiedText(resolved.into_boxed_str())));
                    }
                }
                "identifier" => {
                    let callee = schemas::node_text(target, source);
                    if callee == "alias" {
                        apply_alias_call(node, source, tables, env);
                    }
                    if env.is_local(callee) == Flag::Lowered
                        && KERNEL_EXPORTS.binary_search(&callee).is_ok()
                    {
                        let resolved = format!("{KERNEL_MODULE}.{callee}");
                        drop(out.insert(span, ExQualifiedText(resolved.into_boxed_str())));
                    }
                    if matches!(callee, "defmodule" | "defprotocol" | "defimpl") {
                        walk_module_call(node, source, source_len, tables, env, out);
                        return;
                    }
                }
                _ => {}
            }
        }
        walk_children(node, source, source_len, tables, env, out);
        return;
    }

    if kind == "identifier" {
        let name = schemas::node_text(node, source);
        let is_dot_right = node.parent().is_some_and(|parent| {
            parent.kind() == "dot"
                && parent
                    .child_by_field_id(tables.ts_field_id_for(Field::Right))
                    .is_some_and(|right| right.id() == node.id())
        });
        if !is_dot_right
            && env.is_local(name) == Flag::Lowered
            && KERNEL_EXPORTS.binary_search(&name).is_ok()
        {
            let resolved = format!("{KERNEL_MODULE}.{name}");
            drop(out.insert(span, ExQualifiedText(resolved.into_boxed_str())));
        }
        return;
    }

    let scoped = matches!(kind, "do_block" | "stab_clause" | "else_block" | "rescue_block");
    if scoped {
        env.push_frame();
    }
    walk_children(node, source, source_len, tables, env, out);
    if scoped {
        env.pop_frame();
    }
}

/// Walk a `defmodule` / `defprotocol` / `defimpl` call with module-name tracking and scoped aliases.
fn walk_module_call(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    source_len: Offset,
    tables: &ExGrammarTables,
    env: &mut AliasEnv,
    out: &mut HashMap<ExSpanKey, ExQualifiedText>,
) {
    let mut mod_pushed = Flag::Lowered;
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() == "arguments"
            && let Some(first) = child.named_child(0_u32)
            && first.kind() == "alias"
        {
            let name_clean: String = schemas::node_text(first, source)
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .collect();
            let full = match env.current_module() {
                ModuleName::Present(parent) => format!("{parent}.{name_clean}"),
                ModuleName::Absent => name_clean,
            };
            env.module_stack.push(full.into_boxed_str());
            mod_pushed = Flag::Raised;
            break;
        }
    }
    env.push_frame();
    let mut do_cur = node.walk();
    for child in node.named_children(&mut do_cur) {
        if child.kind() == "do_block" {
            hoist_module_defs(child, source, tables, env);
        }
    }
    walk_children(node, source, source_len, tables, env, out);
    env.pop_frame();
    if mod_pushed == Flag::Raised {
        drop(env.module_stack.pop());
    }
}

/// Visit all concrete AST children of `node`.
fn walk_children(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    source_len: Offset,
    tables: &ExGrammarTables,
    env: &mut AliasEnv,
    out: &mut HashMap<ExSpanKey, ExQualifiedText>,
) {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if tables.is_ast(child.kind_id()) == Flag::Raised {
                walk_qualify(child, source, source_len, tables, env, out);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}
