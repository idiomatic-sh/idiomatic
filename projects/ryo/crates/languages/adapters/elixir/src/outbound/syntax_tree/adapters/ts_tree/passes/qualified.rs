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

/// Capacity bound for reusable qualified-name scratch buffers.
const QUALIFY_SCRATCH_CAP: usize = 256_usize;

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

    /// Resolve an Elixir module alias string (e.g. `Bar.Baz`) through active `alias` frames into `out`.
    fn resolve_alias_into(&self, raw: &str, out: &mut String) {
        let start = out.len();
        for ch in raw.chars() {
            if !ch.is_whitespace() {
                out.push(ch);
            }
        }
        let Some(cleaned) = out.get(start..) else {
            return;
        };
        if cleaned.starts_with("Elixir.") {
            out.replace_range(start..start.saturating_add("Elixir.".len()), "");
            return;
        }
        let first = match cleaned.split_once('.') {
            Some((head, _)) => head,
            None => cleaned,
        };
        let first_len = first.len();
        let mut matched = AliasLookup::Absent;
        for frame in self.alias_frames.iter().rev() {
            if let Some(target) = frame.get(first) {
                matched = AliasLookup::Found(target.as_ref());
                break;
            }
        }
        if let AliasLookup::Found(target) = matched {
            out.replace_range(start..start.saturating_add(first_len), target);
        }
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

/// First one or two concrete AST arguments of an `alias` call.
enum FirstTwoArgs<'ast> {
    /// Zero concrete AST arguments.
    None,
    /// Exactly one concrete AST argument.
    One(TsNode<'ast>),
    /// Two or more concrete AST arguments (keeping the first two).
    Two(TsNode<'ast>, TsNode<'ast>),
}

/// Follow-up action after inspecting a `call` node during qualified-name resolution.
enum CallStepOutcome {
    /// Standard call children already pushed onto `stack`.
    Done,
    /// Caller should enter a `defmodule` / `defprotocol` / `defimpl` scope for this call.
    EnterModule,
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
        stack: vec![QualifyStep::Visit(root)],
        buf: String::with_capacity(64_usize),
        segments: Vec::with_capacity(8_usize),
    };
    while let Some(step) = walker.stack.pop() {
        match step {
            QualifyStep::PopFrame => walker.env.pop_frame(),
            QualifyStep::PopModule => drop(walker.env.module_stack.pop()),
            QualifyStep::Visit(node) => match node.kind() {
                "alias" => walker.visit_alias(node),
                "dot" => walker.visit_dot(node),
                "call" => {
                    if matches!(walker.visit_call(node), CallStepOutcome::EnterModule) {
                        walker.enter_module_call(node);
                    }
                }
                "identifier" => walker.visit_identifier(node),
                kind => {
                    if matches!(
                        kind,
                        "do_block" | "stab_clause" | "else_block" | "rescue_block"
                    ) {
                        walker.env.push_frame();
                        walker.stack.push(QualifyStep::PopFrame);
                    }
                    walker.push_ast_children(node);
                }
            },
        }
    }
    walker.out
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
    /// Explicit worklist stack.
    stack: Vec<QualifyStep<'ast>>,
    /// Reusable qualified-name formatting buffer.
    buf: String,
    /// Reusable right-segment scratch stack for chained `dot` module expressions.
    segments: Vec<TsNode<'ast>>,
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
    /// Resolve a module prefix expression (`alias`, `__MODULE__`, or `dot` of `__MODULE__`) into `self.buf`.
    fn resolve_module_expr_into(&mut self, node: TsNode<'ast>) -> Flag {
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        self.buf.clear();
        if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
            self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
        }
        self.segments.clear();
        if self.segments.capacity() > QUALIFY_SCRATCH_CAP {
            self.segments.shrink_to(QUALIFY_SCRATCH_CAP);
        }
        let mut base_node = node;
        let mut valid = Flag::Raised;
        for cur in core::iter::successors(Some(node), |next| {
            if next.kind() == "dot" {
                next.child_by_field_id(left_id)
            } else {
                None
            }
        }) {
            if cur.kind() == "dot" {
                if cur.child_by_field_id(left_id).is_none() {
                    valid = Flag::Lowered;
                    break;
                }
                let Some(right) = cur.child_by_field_id(right_id) else {
                    valid = Flag::Lowered;
                    break;
                };
                if right.kind() != "alias" {
                    valid = Flag::Lowered;
                    break;
                }
                self.segments.push(right);
            } else {
                base_node = cur;
            }
        }
        if valid == Flag::Lowered {
            return Flag::Lowered;
        }
        match base_node.kind() {
            "alias" => {
                self.env
                    .resolve_alias_into(schemas::node_text(base_node, self.source), &mut self.buf);
            }
            "identifier" => {
                if schemas::node_text(base_node, self.source) == "__MODULE__"
                    && let ModuleName::Present(cur) = self.env.current_module()
                {
                    self.buf.push_str(cur);
                }
            }
            _ => {}
        }
        if self.buf.is_empty() {
            return Flag::Lowered;
        }
        for &seg in self.segments.iter().rev() {
            self.buf.push('.');
            self.buf.extend(
                schemas::node_text(seg, self.source)
                    .chars()
                    .filter(|ch| !ch.is_whitespace()),
            );
        }
        Flag::Raised
    }

    /// Resolve a `dot` node (`Mod.fun` or `:erlang.fun`) into `self.buf`, returning `Raised` when static.
    fn resolve_dot_into(&mut self, dot_node: TsNode<'ast>) -> Flag {
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        let (Some(left), Some(right)) = (
            dot_node.child_by_field_id(left_id),
            dot_node.child_by_field_id(right_id),
        ) else {
            return Flag::Lowered;
        };
        if !matches!(right.kind(), "identifier" | "operator_identifier" | "alias") {
            return Flag::Lowered;
        }
        let right_text = schemas::node_text(right, self.source);
        match left.kind() {
            "alias" | "dot" | "identifier" => {
                if self.resolve_module_expr_into(left) == Flag::Lowered {
                    Flag::Lowered
                } else {
                    self.buf.push('.');
                    self.buf.push_str(right_text);
                    Flag::Raised
                }
            }
            "atom" => {
                self.buf.clear();
                if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
                    self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
                }
                self.buf.push_str(schemas::node_text(left, self.source));
                self.buf.push('.');
                self.buf.push_str(right_text);
                Flag::Raised
            }
            _ => Flag::Lowered,
        }
    }

    /// Process an `alias ...` directive call and update `self.env`.
    fn apply_alias_call(&mut self, call_node: TsNode<'ast>) {
        let NamedChildMatch::Found(args_node) = find_named_child(call_node, "arguments") else {
            return;
        };
        let mut first_two = FirstTwoArgs::None;
        let mut arg_cursor = args_node.walk();
        for child in args_node.named_children(&mut arg_cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                first_two = match first_two {
                    FirstTwoArgs::None => FirstTwoArgs::One(child),
                    FirstTwoArgs::One(first) => FirstTwoArgs::Two(first, child),
                    FirstTwoArgs::Two(first, second) => {
                        first_two = FirstTwoArgs::Two(first, second);
                        break;
                    }
                };
            }
        }
        let (first, as_opt) = match first_two {
            FirstTwoArgs::None => return,
            FirstTwoArgs::One(first) => (first, ExAsOption::Absent),
            FirstTwoArgs::Two(first, second) => {
                let opt = if second.kind() == "keywords" {
                    extract_as_option(second, self.source, self.tables)
                } else {
                    ExAsOption::Absent
                };
                (first, opt)
            }
        };

        if first.kind() == "dot" {
            let left_id = self.tables.ts_field_id_for(Field::Left);
            let right_id = self.tables.ts_field_id_for(Field::Right);
            if let (Some(left), Some(right)) = (
                first.child_by_field_id(left_id),
                first.child_by_field_id(right_id),
            ) && right.kind() == "tuple"
            {
                if self.resolve_module_expr_into(left) == Flag::Raised {
                    let prefix_len = self.buf.len();
                    let mut tup_cursor = right.walk();
                    for elem in right.named_children(&mut tup_cursor) {
                        if elem.kind() == "alias" {
                            self.buf.truncate(prefix_len);
                            if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
                                self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
                            }
                            self.buf.push('.');
                            self.buf.extend(
                                schemas::node_text(elem, self.source)
                                    .chars()
                                    .filter(|ch| !ch.is_whitespace()),
                            );
                            self.env
                                .add_alias(last_segment(&self.buf), self.buf.as_str());
                        }
                    }
                }
                return;
            }
        }

        if self.resolve_module_expr_into(first) == Flag::Raised {
            let short = match as_opt {
                ExAsOption::Alias(name) => name,
                ExAsOption::Absent => last_segment(&self.buf),
            };
            self.env.add_alias(short, self.buf.as_str());
        }
    }

    /// Resolve and record an `alias` node.
    fn visit_alias(&mut self, node: TsNode<'ast>) {
        let span = ExSpanKey::from(schemas::node_span(node, self.root_id, self.source_len));
        self.buf.clear();
        if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
            self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
        }
        self.env
            .resolve_alias_into(schemas::node_text(node, self.source), &mut self.buf);
        if !self.buf.is_empty() {
            drop(
                self.out
                    .insert(span, ExQualifiedText(Box::from(self.buf.as_str()))),
            );
        }
    }

    /// Resolve and record a `dot` node, then push its traversable children.
    fn visit_dot(&mut self, node: TsNode<'ast>) {
        let span = ExSpanKey::from(schemas::node_span(node, self.root_id, self.source_len));
        if self.resolve_dot_into(node) == Flag::Raised {
            drop(
                self.out
                    .insert(span, ExQualifiedText(Box::from(self.buf.as_str()))),
            );
        }
        self.push_dot_children(node);
    }

    /// Resolve and record a `call` node, signaling module entry when `callee` opens a module scope.
    fn visit_call(&mut self, node: TsNode<'ast>) -> CallStepOutcome {
        let span = ExSpanKey::from(schemas::node_span(node, self.root_id, self.source_len));
        let target_id = self.tables.ts_field_id_for(Field::Target);
        if let Some(target) = node.child_by_field_id(target_id) {
            match target.kind() {
                "dot" => {
                    if self.resolve_dot_into(target) == Flag::Raised {
                        drop(
                            self.out
                                .insert(span, ExQualifiedText(Box::from(self.buf.as_str()))),
                        );
                    }
                }
                "identifier" => {
                    let callee = schemas::node_text(target, self.source);
                    if callee == "alias" {
                        self.apply_alias_call(node);
                    }
                    if self.env.is_local(callee) == Flag::Lowered
                        && KERNEL_EXPORTS.binary_search(&callee).is_ok()
                    {
                        self.buf.clear();
                        if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
                            self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
                        }
                        self.buf.push_str(KERNEL_MODULE);
                        self.buf.push('.');
                        self.buf.push_str(callee);
                        drop(
                            self.out
                                .insert(span, ExQualifiedText(Box::from(self.buf.as_str()))),
                        );
                    }
                    if matches!(callee, "defmodule" | "defprotocol" | "defimpl") {
                        return CallStepOutcome::EnterModule;
                    }
                }
                _ => {}
            }
        }
        self.push_ast_children(node);
        CallStepOutcome::Done
    }

    /// Resolve and record an unshadowed `Kernel` `identifier` node.
    fn visit_identifier(&mut self, node: TsNode<'ast>) {
        let name = schemas::node_text(node, self.source);
        if self.env.is_local(name) == Flag::Lowered && KERNEL_EXPORTS.binary_search(&name).is_ok() {
            let span = ExSpanKey::from(schemas::node_span(node, self.root_id, self.source_len));
            self.buf.clear();
            if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
                self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
            }
            self.buf.push_str(KERNEL_MODULE);
            self.buf.push('.');
            self.buf.push_str(name);
            drop(
                self.out
                    .insert(span, ExQualifiedText(Box::from(self.buf.as_str()))),
            );
        }
    }

    /// Collect top-level `def`/`defp`/`defmacro`/`defmacrop` names in a `do_block` to shadow `Kernel`.
    fn hoist_module_defs(&mut self, do_block: TsNode<'ast>) {
        let target_id = self.tables.ts_field_id_for(Field::Target);
        let left_id = self.tables.ts_field_id_for(Field::Left);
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
                    schemas::node_text(target, self.source),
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
                    "identifier" => self.env.add_local(schemas::node_text(head, self.source)),
                    "call" => {
                        if let Some(fn_name) = head.child_by_field_id(target_id)
                            && fn_name.kind() == "identifier"
                        {
                            self.env.add_local(schemas::node_text(fn_name, self.source));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Enter a `defmodule` / `defprotocol` / `defimpl` call with module-name tracking and scoped aliases.
    fn enter_module_call(&mut self, node: TsNode<'ast>) {
        if let NamedChildMatch::Found(args) = find_named_child(node, "arguments")
            && let Some(first) = args.named_child(0_u32)
            && first.kind() == "alias"
        {
            self.buf.clear();
            if self.buf.capacity() > QUALIFY_SCRATCH_CAP {
                self.buf.shrink_to(QUALIFY_SCRATCH_CAP);
            }
            if let ModuleName::Present(parent) = self.env.current_module() {
                self.buf.push_str(parent);
                self.buf.push('.');
            }
            self.buf.extend(
                schemas::node_text(first, self.source)
                    .chars()
                    .filter(|ch| !ch.is_whitespace()),
            );
            self.env.module_stack.push(Box::from(self.buf.as_str()));
            self.stack.push(QualifyStep::PopModule);
        }
        self.env.push_frame();
        self.stack.push(QualifyStep::PopFrame);
        let mut do_cur = node.walk();
        for child in node.named_children(&mut do_cur) {
            if child.kind() == "do_block" {
                self.hoist_module_defs(child);
            }
        }
        self.push_ast_children(node);
    }

    /// Push concrete AST children of a `dot` node onto `self.stack` in reverse order, skipping `right` identifier.
    fn push_dot_children(&mut self, node: TsNode<'ast>) {
        let right_id = self.tables.ts_field_id_for(Field::Right);
        let dot_right = node.child_by_field_id(right_id);
        let base = self.stack.len();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised
                && !(child.kind() == "identifier"
                    && dot_right.is_some_and(|right| right.id() == child.id()))
            {
                self.stack.push(QualifyStep::Visit(child));
            }
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push all concrete AST children of `node` onto `self.stack` in reverse grammar order.
    fn push_ast_children(&mut self, node: TsNode<'ast>) {
        let base = self.stack.len();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                self.stack.push(QualifyStep::Visit(child));
            }
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }
}
