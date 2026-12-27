//! Lazy per-file Elixir alias-resolution and `Kernel` table for `SyntaxProperty::QualifiedName`.

use super::super::constants::{KERNEL_EXPORTS, KERNEL_MODULE};
use super::super::schemas;
use super::super::types::{
    ExGrammarTables, ExQualifiedText, ExRootNodeId, ExSourceText, ExSpanKey,
};
use crate::domain::labels::types::Field;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};
use tree_sitter::{Node as TsNode, Tree};

/// Concatenate two qualified-name segments with `.` in a single exact-sized allocation.
fn join_dot(lhs: &str, rhs: &str) -> String {
    let mut out =
        String::with_capacity(lhs.len().saturating_add(1_usize).saturating_add(rhs.len()));
    out.push_str(lhs);
    out.push('.');
    out.push_str(rhs);
    out
}

/// Lexical alias resolution environment stacked per Elixir scope.
struct AliasEnv {
    /// Stack of alias maps (`short_name -> canonical_module_name`).
    alias_frames: Vec<FxHashMap<Box<str>, Box<str>>>,
    /// Flat stack of locally bound variable/function names shadowing `Kernel`.
    local_names: Vec<Box<str>>,
    /// Saved `local_names.len()` mark for each open scope frame.
    local_marks: Vec<usize>,
    /// Reference counts of active local bindings for O(1) lookup.
    local_counts: FxHashMap<Box<str>, usize>,
    /// Stack of enclosing module full names for `__MODULE__` expansion.
    module_stack: Vec<Box<str>>,
}

/// Closed lookup result for a stacked alias frame search.
enum AliasLookup<'a> {
    /// Found target canonical module name.
    Found(&'a str),
    /// No active alias matched.
    Absent,
}

impl AliasEnv {
    /// Create a root alias environment.
    fn new() -> Self {
        Self {
            alias_frames: vec![FxHashMap::with_hasher(FxBuildHasher)],
            local_names: Vec::new(),
            local_marks: vec![0_usize],
            local_counts: FxHashMap::with_hasher(FxBuildHasher),
            module_stack: Vec::new(),
        }
    }

    /// Push a new lexical scope frame.
    fn push_frame(&mut self) {
        self.alias_frames
            .push(FxHashMap::with_hasher(FxBuildHasher));
        self.local_marks.push(self.local_names.len());
    }

    /// Pop the innermost lexical scope frame.
    fn pop_frame(&mut self) {
        if self.alias_frames.len() > 1_usize {
            drop(self.alias_frames.pop());
            if let Some(mark) = self.local_marks.pop() {
                for name in self.local_names.drain(mark..) {
                    let remove = if let Some(count) = self.local_counts.get_mut(name.as_ref()) {
                        *count = count.saturating_sub(1_usize);
                        *count == 0_usize
                    } else {
                        false
                    };
                    if remove {
                        let removed = self.local_counts.remove(name.as_ref());
                        debug_assert_eq!(
                            removed,
                            Some(0_usize),
                            "popped binding count should reach zero"
                        );
                    }
                }
            }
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
        if let Some(count) = self.local_counts.get_mut(name) {
            *count = count.saturating_add(1_usize);
        } else {
            let prev = self.local_counts.insert(name.into(), 1_usize);
            debug_assert!(prev.is_none(), "absent key checked before insert");
        }
        self.local_names.push(name.into());
    }

    /// Whether `name` is shadowed by any active local binding (O(1)).
    fn is_local(&self, name: &str) -> Flag {
        if self.local_counts.contains_key(name) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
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
        let mut matched = AliasLookup::Absent;
        for frame in self.alias_frames.iter().rev() {
            if let Some(target) = frame.get(first) {
                matched = AliasLookup::Found(target.as_ref());
                break;
            }
        }
        if let AliasLookup::Found(target) = matched {
            return match rest {
                Some(suffix) => join_dot(target, suffix),
                None => target.to_owned(),
            };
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

/// Resolve a module prefix expression (`alias`, `__MODULE__`, or `dot` of `__MODULE__`) iteratively.
fn resolve_module_expr(
    mut node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    env: &AliasEnv,
) -> String {
    let left_id = tables.ts_field_id_for(Field::Left);
    let right_id = tables.ts_field_id_for(Field::Right);
    let mut right_segments = Vec::new();
    let mut valid = Flag::Raised;
    while node.kind() == "dot" {
        let (Some(left), Some(right)) = (
            node.child_by_field_id(left_id),
            node.child_by_field_id(right_id),
        ) else {
            valid = Flag::Lowered;
            break;
        };
        if right.kind() != "alias" {
            valid = Flag::Lowered;
            break;
        }
        right_segments.push(right);
        node = left;
    }
    if valid == Flag::Lowered {
        return String::new();
    }
    let mut base = match node.kind() {
        "alias" => env.resolve_alias(schemas::node_text(node, source)),
        "identifier" => {
            if schemas::node_text(node, source) == "__MODULE__"
                && let ModuleName::Present(cur) = env.current_module()
            {
                cur.to_owned()
            } else {
                String::new()
            }
        }
        _ => String::new(),
    };
    if base.is_empty() {
        return String::new();
    }
    for seg in right_segments.into_iter().rev() {
        base.push('.');
        base.extend(
            schemas::node_text(seg, source)
                .chars()
                .filter(|ch| !ch.is_whitespace()),
        );
    }
    base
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
                let mut full_buf = String::with_capacity(prefix.len().saturating_add(16_usize));
                let mut tup_cursor = right.walk();
                for elem in right.named_children(&mut tup_cursor) {
                    if elem.kind() == "alias" {
                        full_buf.clear();
                        full_buf.push_str(&prefix);
                        full_buf.push('.');
                        full_buf.extend(
                            schemas::node_text(elem, source)
                                .chars()
                                .filter(|ch| !ch.is_whitespace()),
                        );
                        env.add_alias(last_segment(&full_buf), &full_buf);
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
) -> FxHashMap<ExSpanKey, ExQualifiedText> {
    let root = tree.root_node();
    let mut walker = QualifyWalker {
        root_id: ExRootNodeId(root.id()),
        source,
        source_len,
        tables,
        env: AliasEnv::new(),
        out: FxHashMap::with_hasher(FxBuildHasher),
    };
    walker.run(root);
    walker.out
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
            let mut mod_name = resolve_module_expr(left, source, tables, env);
            if mod_name.is_empty() {
                String::new()
            } else {
                mod_name.reserve(1_usize.saturating_add(right_text.len()));
                mod_name.push('.');
                mod_name.push_str(right_text);
                mod_name
            }
        }
        "atom" => {
            let mod_atom = schemas::node_text(left, source);
            join_dot(mod_atom, right_text)
        }
        _ => String::new(),
    }
}

/// Closed result of finding the first named child matching a grammar kind.
enum NamedChildMatch<'ast> {
    /// Matching child node.
    Found(TsNode<'ast>),
    /// No child matched.
    Absent,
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
        if let NamedChildMatch::Found(args) = find_named_child(stmt, "arguments")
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

/// Iterative walker state for scope-aware Elixir qualified-name resolution.
struct QualifyWalker<'ast, 'a> {
    /// O(1) root node id for span clamping.
    root_id: ExRootNodeId,
    /// Source text.
    source: ExSourceText<'ast>,
    /// Source byte length for span clamping.
    source_len: Offset,
    /// Precomputed grammar tables.
    tables: &'a ExGrammarTables,
    /// Active lexical alias and local-shadowing environment.
    env: AliasEnv,
    /// Collected span -> qualified-name output map.
    out: FxHashMap<ExSpanKey, ExQualifiedText>,
}

/// One pending work item for iterative Elixir qualified-name traversal.
enum QualifyStep<'ast> {
    /// Visit an AST node in lexical order.
    Visit(TsNode<'ast>),
    /// Pop the innermost lexical alias/local frame on scope exit.
    PopFrame,
    /// Pop the innermost enclosing module name on module exit.
    PopModule,
}

impl<'ast> QualifyWalker<'ast, '_> {
    /// Iteratively walk `root` in lexical order, resolving aliases and `Kernel` qualified names.
    fn run(&mut self, root: TsNode<'ast>) {
        let mut stack = vec![QualifyStep::Visit(root)];
        while let Some(step) = stack.pop() {
            match step {
                QualifyStep::PopFrame => self.env.pop_frame(),
                QualifyStep::PopModule => drop(self.env.module_stack.pop()),
                QualifyStep::Visit(node) => self.step_qualify(node, &mut stack),
            }
        }
    }

    /// Process one AST node during qualified-name resolution and enqueue child work onto `stack`.
    fn step_qualify(&mut self, node: TsNode<'ast>, stack: &mut Vec<QualifyStep<'ast>>) {
        let kind = node.kind();
        let span = ExSpanKey::from(schemas::node_span(node, self.root_id, self.source_len));

        if kind == "alias" {
            let resolved = self
                .env
                .resolve_alias(schemas::node_text(node, self.source));
            if !resolved.is_empty() {
                drop(
                    self.out
                        .insert(span, ExQualifiedText(resolved.into_boxed_str())),
                );
            }
            return;
        }

        if kind == "dot" {
            let resolved = resolve_dot(node, self.source, self.tables, &self.env);
            if !resolved.is_empty() {
                drop(
                    self.out
                        .insert(span, ExQualifiedText(resolved.into_boxed_str())),
                );
            }
            push_dot_children(node, self.tables, stack);
            return;
        }

        if kind == "call" {
            let target_id = self.tables.ts_field_id_for(Field::Target);
            if let Some(target) = node.child_by_field_id(target_id) {
                match target.kind() {
                    "dot" => {
                        let resolved = resolve_dot(target, self.source, self.tables, &self.env);
                        if !resolved.is_empty() {
                            drop(
                                self.out
                                    .insert(span, ExQualifiedText(resolved.into_boxed_str())),
                            );
                        }
                    }
                    "identifier" => {
                        let callee = schemas::node_text(target, self.source);
                        if callee == "alias" {
                            apply_alias_call(node, self.source, self.tables, &mut self.env);
                        }
                        if self.env.is_local(callee) == Flag::Lowered
                            && KERNEL_EXPORTS.binary_search(&callee).is_ok()
                        {
                            let resolved = join_dot(KERNEL_MODULE, callee);
                            drop(
                                self.out
                                    .insert(span, ExQualifiedText(resolved.into_boxed_str())),
                            );
                        }
                        if matches!(callee, "defmodule" | "defprotocol" | "defimpl") {
                            enter_module_call(node, self.source, self.tables, &mut self.env, stack);
                            return;
                        }
                    }
                    _ => {}
                }
            }
            push_ast_children(node, self.tables, stack);
            return;
        }

        if kind == "identifier" {
            let name = schemas::node_text(node, self.source);
            if self.env.is_local(name) == Flag::Lowered
                && KERNEL_EXPORTS.binary_search(&name).is_ok()
            {
                let resolved = join_dot(KERNEL_MODULE, name);
                drop(
                    self.out
                        .insert(span, ExQualifiedText(resolved.into_boxed_str())),
                );
            }
            return;
        }

        let scoped = matches!(
            kind,
            "do_block" | "stab_clause" | "else_block" | "rescue_block"
        );
        if scoped {
            self.env.push_frame();
            stack.push(QualifyStep::PopFrame);
        }
        push_ast_children(node, self.tables, stack);
    }
}

/// Enter a `defmodule` / `defprotocol` / `defimpl` call with module-name tracking and scoped aliases.
fn enter_module_call<'ast>(
    node: TsNode<'ast>,
    source: ExSourceText<'ast>,
    tables: &ExGrammarTables,
    env: &mut AliasEnv,
    stack: &mut Vec<QualifyStep<'ast>>,
) {
    if let NamedChildMatch::Found(args) = find_named_child(node, "arguments")
        && let Some(first) = args.named_child(0_u32)
        && first.kind() == "alias"
    {
        let name_clean: String = schemas::node_text(first, source)
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect();
        let full = match env.current_module() {
            ModuleName::Present(parent) => join_dot(parent, &name_clean),
            ModuleName::Absent => name_clean,
        };
        env.module_stack.push(full.into_boxed_str());
        stack.push(QualifyStep::PopModule);
    }
    env.push_frame();
    stack.push(QualifyStep::PopFrame);
    let mut do_cur = node.walk();
    for child in node.named_children(&mut do_cur) {
        if child.kind() == "do_block" {
            hoist_module_defs(child, source, tables, env);
        }
    }
    push_ast_children(node, tables, stack);
}

/// Push concrete AST children of a `dot` node onto `stack` in reverse order, skipping `right` identifier.
fn push_dot_children<'ast>(
    node: TsNode<'ast>,
    tables: &ExGrammarTables,
    stack: &mut Vec<QualifyStep<'ast>>,
) {
    let right_id = tables.ts_field_id_for(Field::Right);
    let dot_right = node.child_by_field_id(right_id);
    let base = stack.len();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if tables.is_ast(child.kind_id()) == Flag::Raised
                && !(child.kind() == "identifier"
                    && dot_right.is_some_and(|right| right.id() == child.id()))
            {
                stack.push(QualifyStep::Visit(child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = stack.get_mut(base..) {
        pushed.reverse();
    }
}

/// Push all concrete AST children of `node` onto `stack` in reverse grammar order.
fn push_ast_children<'ast>(
    node: TsNode<'ast>,
    tables: &ExGrammarTables,
    stack: &mut Vec<QualifyStep<'ast>>,
) {
    let base = stack.len();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if tables.is_ast(child.kind_id()) == Flag::Raised {
                stack.push(QualifyStep::Visit(child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = stack.get_mut(base..) {
        pushed.reverse();
    }
}
