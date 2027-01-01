//! Lazy per-file Elixir alias-resolution and `Kernel` table for `SyntaxProperty::QualifiedName`.

use super::super::constants::{
    AS_OPTION_KEY, CURRENT_MODULE_MACRO, ELIXIR_NAMESPACE_PREFIX, EMPTY_TEXT, KERNEL_EXPORTS,
    KERNEL_MODULE, KW_ALIAS, KW_DEF, KW_DEFGUARD, KW_DEFGUARDP, KW_DEFIMPL, KW_DEFMACRO,
    KW_DEFMACROP, KW_DEFMODULE, KW_DEFP, KW_DEFPROTOCOL, QUALIFY_SCRATCH_CAP,
};
use super::super::schemas;
use super::super::types::{
    AliasName, ExKeyBuffer, ExNode, ExQualifiedText, ExSlice, ExSourceText, ExSpanKey, FrameMark,
    LocalCount, LocalIdent, ModulePath, NodeSlot, ScratchCap,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_elixir::{Field, NodeKind};

/// Active alias binding together with the lexical frame depth that introduced it.
struct AliasEntry {
    /// Canonical module path bound to the short alias name.
    target: ModulePath,
    /// Open frame count (`alias_marks.len()`) when this entry was written.
    depth: FrameMark,
}

/// Prior alias binding restored when an inner lexical scope frame exits.
enum PrevAlias {
    /// No alias existed for `short` prior to this scope binding.
    Absent,
    /// Enclosing scope mapped `short` to this canonical module path and depth.
    Replaced(AliasEntry),
}

/// Undo record restoring one `AliasEnv::aliases` entry on lexical scope exit.
struct AliasUndo {
    /// Short alias name mutated in the inner frame.
    short: AliasName,
    /// Previous binding in enclosing scopes, if any.
    prev: PrevAlias,
}

/// Lexical alias resolution environment stacked per Elixir scope.
struct AliasEnv {
    /// Active alias table (`short_name -> canonical_module_name + depth`) for O(1) lookup.
    aliases: FxHashMap<AliasName, AliasEntry>,
    /// Flat undo stack restoring outer aliases when inner scopes pop.
    alias_undo: Vec<AliasUndo>,
    /// Saved `alias_undo.len()` mark for each open scope frame.
    alias_marks: Vec<FrameMark>,
    /// Flat stack of locally bound variable/function names shadowing `Kernel`.
    local_names: Vec<LocalIdent>,
    /// Saved `local_names.len()` mark for each open scope frame.
    local_marks: Vec<FrameMark>,
    /// Reference counts of active local bindings for O(1) lookup.
    local_counts: FxHashMap<LocalIdent, LocalCount>,
    /// Stack of enclosing module full names for `__MODULE__` expansion.
    module_stack: Vec<ModulePath>,
}

impl AliasEnv {
    /// Create a root alias environment.
    fn new() -> Self {
        Self {
            aliases: FxHashMap::with_hasher(FxBuildHasher),
            alias_undo: Vec::new(),
            alias_marks: vec![FrameMark(0_usize)],
            local_names: Vec::new(),
            local_marks: vec![FrameMark(0_usize)],
            local_counts: FxHashMap::with_hasher(FxBuildHasher),
            module_stack: Vec::new(),
        }
    }

    /// Push a new lexical scope frame.
    fn push_frame(&mut self) {
        self.alias_marks.push(FrameMark(self.alias_undo.len()));
        self.local_marks.push(FrameMark(self.local_names.len()));
    }

    /// Pop the innermost lexical scope frame.
    fn pop_frame(&mut self) {
        if self.alias_marks.len() > 1_usize {
            if let Some(alias_mark) = self.alias_marks.pop() {
                for undo in self.alias_undo.drain(alias_mark.0..).rev() {
                    match undo.prev {
                        PrevAlias::Absent => {
                            let removed = self.aliases.remove(undo.short.0.as_ref());
                            debug_assert!(removed.is_some(), "popped alias should exist");
                        }
                        PrevAlias::Replaced(prev_target) => {
                            let prev = self.aliases.insert(undo.short, prev_target);
                            debug_assert!(prev.is_some(), "restored alias should replace inner");
                        }
                    }
                }
            }
            if let Some(mark) = self.local_marks.pop() {
                for name in self.local_names.drain(mark.0..) {
                    let remove = if let Some(count) = self.local_counts.get_mut(name.0.as_ref()) {
                        count.0 = count.0.saturating_sub(1_usize);
                        count.0 == 0_usize
                    } else {
                        false
                    };
                    if remove {
                        let removed = self.local_counts.remove(name.0.as_ref());
                        debug_assert_eq!(
                            removed,
                            Some(LocalCount(0_usize)),
                            "popped binding count should reach zero"
                        );
                    }
                }
            }
        }
    }

    /// Record a module alias `short -> full` in the active frame.
    fn add_alias(&mut self, short: ExSlice<'_>, full: ExSlice<'_>) {
        let depth = FrameMark(self.alias_marks.len());
        if let Some(entry) = self.aliases.get_mut(short.0) {
            if entry.depth == depth {
                entry.target = ModulePath(full.0.into());
                return;
            }
            let prev_entry = core::mem::replace(
                entry,
                AliasEntry {
                    target: ModulePath(full.0.into()),
                    depth,
                },
            );
            self.alias_undo.push(AliasUndo {
                short: AliasName(short.0.into()),
                prev: PrevAlias::Replaced(prev_entry),
            });
            return;
        }
        let prev = self.aliases.insert(
            AliasName(short.0.into()),
            AliasEntry {
                target: ModulePath(full.0.into()),
                depth,
            },
        );
        debug_assert!(prev.is_none(), "absent key checked before insert");
        self.alias_undo.push(AliasUndo {
            short: AliasName(short.0.into()),
            prev: PrevAlias::Absent,
        });
    }

    /// Record a local identifier binding in the active frame.
    fn add_local(&mut self, name: ExSlice<'_>) {
        if let Some(count) = self.local_counts.get_mut(name.0) {
            count.0 = count.0.saturating_add(1_usize);
        } else {
            let prev = self
                .local_counts
                .insert(LocalIdent(name.0.into()), LocalCount(1_usize));
            debug_assert!(prev.is_none(), "absent key checked before insert");
        }
        self.local_names.push(LocalIdent(name.0.into()));
    }

    /// Whether `name` is shadowed by any active local binding (O(1)).
    fn is_local(&self, name: ExSlice<'_>) -> Flag {
        if self.local_counts.contains_key(name.0) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Resolve an Elixir module alias string (e.g. `Bar.Baz`) through active `alias` frames into `out`.
    fn resolve_alias_into(&self, raw: ExSlice<'_>, out: &mut ExKeyBuffer) {
        let start = out.0.len();
        for ch in raw.0.chars() {
            if !ch.is_whitespace() {
                out.0.push(ch);
            }
        }
        let Some(cleaned) = out.0.get(start..) else {
            return;
        };
        if cleaned.starts_with(ELIXIR_NAMESPACE_PREFIX) {
            out.0.replace_range(
                start..start.saturating_add(ELIXIR_NAMESPACE_PREFIX.len()),
                EMPTY_TEXT,
            );
            return;
        }
        let first = match cleaned.split_once('.') {
            Some((head, _)) => head,
            None => cleaned,
        };
        let first_len = first.len();
        if let Some(entry) = self.aliases.get(first) {
            out.0.replace_range(
                start..start.saturating_add(first_len),
                entry.target.0.as_ref(),
            );
        }
    }

    /// Current enclosing module full name, if inside `defmodule` / `defprotocol`.
    fn current_module(&self) -> ModuleName<'_> {
        match self.module_stack.last() {
            Some(name) => ModuleName::Present(ExSlice(name.0.as_ref())),
            None => ModuleName::Absent,
        }
    }
}

/// Closed enclosing-module lookup.
enum ModuleName<'a> {
    /// Outside any module definition.
    Absent,
    /// Inside this canonical module name.
    Present(ExSlice<'a>),
}

/// Extract the last dot-separated segment of a module name (default alias target).
fn last_segment(module_name: ExSlice<'_>) -> ExSlice<'_> {
    ExSlice(module_name.0.rsplit('.').next().unwrap_or(module_name.0))
}

/// Closed result of inspecting an `alias ..., as: Name` keyword option.
enum ExAsOption<'ast> {
    /// No `as:` alias option was supplied.
    Absent,
    /// Explicit `as: Target` alias spelling.
    Alias(ExSlice<'ast>),
}

/// Extract the `as:` alias override from a `Keywords` node, if present.
fn extract_as_option<'ast>(
    nodes: &[FlatNode<NodeKind, Field>],
    keywords_node: ExNode,
    source: ExSourceText<'ast>,
) -> ExAsOption<'ast> {
    let Some(&kw_flat) = nodes.get(schemas::u32_to_usize(keywords_node.0)) else {
        return ExAsOption::Absent;
    };
    let kw_end = u32::from(kw_flat.subtree_end());
    let mut pair_idx = keywords_node.0.saturating_add(1_u32);
    while pair_idx < kw_end {
        let Some(&pflat) = nodes.get(schemas::u32_to_usize(pair_idx)) else {
            break;
        };
        if pflat.kind() == NodeKind::Pair
            && let NodeSlot::Present(key_node) =
                schemas::child_by_field(nodes, ExNode(pair_idx), Field::Key)
        {
            let key_text = schemas::node_text(nodes, key_node, source)
                .trim_end()
                .strip_suffix(':')
                .unwrap_or_default();
            if key_text == AS_OPTION_KEY
                && let NodeSlot::Present(val_node) =
                    schemas::child_by_field(nodes, ExNode(pair_idx), Field::Value)
                && let Some(&vflat) = nodes.get(schemas::u32_to_usize(val_node.0))
                && vflat.kind() == NodeKind::Alias
            {
                return ExAsOption::Alias(ExSlice(schemas::node_text(nodes, val_node, source)));
            }
        }
        pair_idx = u32::from(pflat.subtree_end());
    }
    ExAsOption::Absent
}

/// First one or two direct AST arguments of an `alias` call.
enum FirstTwoArgs {
    /// Zero direct arguments.
    None,
    /// Exactly one direct argument.
    One(ExNode),
    /// Two or more direct arguments (keeping the first two).
    Two(ExNode, ExNode),
}

/// Follow-up action after inspecting a `Call` node during qualified-name resolution.
enum CallStepOutcome {
    /// Standard call children already pushed onto `stack`.
    Done,
    /// Caller should enter a `defmodule` / `defprotocol` / `defimpl` scope for this call.
    EnterModule,
}

/// Resolve scope-aware `SyntaxProperty::QualifiedName` for Elixir `Alias`, `Dot`, `Call`, and `Identifier` nodes.
pub(in super::super) fn collect_qualified_names(
    nodes: &[FlatNode<NodeKind, Field>],
    source: ExSourceText<'_>,
) -> FxHashMap<ExSpanKey, ExQualifiedText> {
    let mut walker = QualifyWalker {
        nodes,
        source,
        env: AliasEnv::new(),
        out: FxHashMap::with_hasher(FxBuildHasher),
        stack: vec![QualifyStep::Visit(ExNode(0_u32))],
        buf: ExKeyBuffer(String::with_capacity(64_usize)),
        segments: Vec::with_capacity(8_usize),
    };
    while let Some(step) = walker.stack.pop() {
        match step {
            QualifyStep::PopFrame => walker.env.pop_frame(),
            QualifyStep::PopModule => drop(walker.env.module_stack.pop()),
            QualifyStep::Visit(node) => {
                let Some(&flat) = walker.nodes.get(schemas::u32_to_usize(node.0)) else {
                    continue;
                };
                if flat.kind() == NodeKind::Alias {
                    walker.visit_alias(node);
                } else if flat.kind() == NodeKind::Dot {
                    walker.visit_dot(node);
                } else if flat.kind() == NodeKind::Call {
                    if matches!(walker.visit_call(node), CallStepOutcome::EnterModule) {
                        walker.enter_module_call(node);
                    }
                } else if flat.kind() == NodeKind::Identifier {
                    walker.visit_identifier(node);
                } else if matches!(
                    flat.kind(),
                    NodeKind::DoBlock
                        | NodeKind::StabClause
                        | NodeKind::ElseBlock
                        | NodeKind::RescueBlock
                ) {
                    walker.env.push_frame();
                    walker.stack.push(QualifyStep::PopFrame);
                    walker.push_children(node);
                } else {
                    walker.push_children(node);
                }
            }
        }
    }
    walker.out
}

/// One pending work item for iterative Elixir qualified-name traversal.
enum QualifyStep {
    /// Visit an AST node in lexical order.
    Visit(ExNode),
    /// Pop the innermost lexical alias/local frame on scope exit.
    PopFrame,
    /// Pop the innermost enclosing module name on module exit.
    PopModule,
}

/// Iterative walker state for scope-aware Elixir qualified-name resolution.
struct QualifyWalker<'ast> {
    /// Flat preorder Elixir AST nodes.
    nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Source text.
    source: ExSourceText<'ast>,
    /// Active lexical alias and local-shadowing environment.
    env: AliasEnv,
    /// Collected span -> qualified-name output map.
    out: FxHashMap<ExSpanKey, ExQualifiedText>,
    /// Explicit worklist stack.
    stack: Vec<QualifyStep>,
    /// Reusable qualified-name formatting buffer.
    buf: ExKeyBuffer,
    /// Reusable right-segment scratch stack for chained `Dot` module expressions.
    segments: Vec<ExNode>,
}

impl QualifyWalker<'_> {
    /// Resolve a module prefix expression (`Alias`, `__MODULE__`, or `Dot` of `__MODULE__`) into `self.buf`.
    fn resolve_module_expr_into(&mut self, node: ExNode) -> Flag {
        schemas::reset_key_buffer(&mut self.buf, ScratchCap(QUALIFY_SCRATCH_CAP));
        self.segments.clear();
        if self.segments.capacity() > QUALIFY_SCRATCH_CAP {
            self.segments.shrink_to(QUALIFY_SCRATCH_CAP);
        }
        let mut cur = node;
        loop {
            let Some(&flat) = self.nodes.get(schemas::u32_to_usize(cur.0)) else {
                return Flag::Lowered;
            };
            if flat.kind() != NodeKind::Dot {
                break;
            }
            let NodeSlot::Present(left) = schemas::child_by_field(self.nodes, cur, Field::Left)
            else {
                return Flag::Lowered;
            };
            let NodeSlot::Present(right) = schemas::child_by_field(self.nodes, cur, Field::Right)
            else {
                return Flag::Lowered;
            };
            let Some(&rflat) = self.nodes.get(schemas::u32_to_usize(right.0)) else {
                return Flag::Lowered;
            };
            if rflat.kind() != NodeKind::Alias {
                return Flag::Lowered;
            }
            self.segments.push(right);
            cur = left;
        }

        let Some(&base_flat) = self.nodes.get(schemas::u32_to_usize(cur.0)) else {
            return Flag::Lowered;
        };
        if base_flat.kind() == NodeKind::Alias {
            self.env.resolve_alias_into(
                ExSlice(schemas::flat_text(base_flat, self.source)),
                &mut self.buf,
            );
        } else if base_flat.kind() == NodeKind::Identifier
            && schemas::flat_text(base_flat, self.source) == CURRENT_MODULE_MACRO
            && let ModuleName::Present(cur_mod) = self.env.current_module()
        {
            self.buf.0.push_str(cur_mod.0);
        } else {
            // Non-static module base expression.
        }
        if self.buf.0.is_empty() {
            return Flag::Lowered;
        }
        for &seg in self.segments.iter().rev() {
            self.buf.0.push('.');
            self.buf.0.extend(
                schemas::node_text(self.nodes, seg, self.source)
                    .chars()
                    .filter(|ch| !ch.is_whitespace()),
            );
        }
        Flag::Raised
    }

    /// Resolve a `Dot` node (`Mod.fun` or `:erlang.fun`) into `self.buf`, returning `Raised` when static.
    fn resolve_dot_into(&mut self, dot_node: ExNode) -> Flag {
        let (NodeSlot::Present(left), NodeSlot::Present(right)) = (
            schemas::child_by_field(self.nodes, dot_node, Field::Left),
            schemas::child_by_field(self.nodes, dot_node, Field::Right),
        ) else {
            return Flag::Lowered;
        };
        let (Some(&lflat), Some(&rflat)) = (
            self.nodes.get(schemas::u32_to_usize(left.0)),
            self.nodes.get(schemas::u32_to_usize(right.0)),
        ) else {
            return Flag::Lowered;
        };
        if !matches!(
            rflat.kind(),
            NodeKind::Identifier | NodeKind::OperatorIdentifier | NodeKind::Alias
        ) {
            return Flag::Lowered;
        }
        let right_text = schemas::flat_text(rflat, self.source);
        if matches!(
            lflat.kind(),
            NodeKind::Alias | NodeKind::Dot | NodeKind::Identifier
        ) {
            if self.resolve_module_expr_into(left) == Flag::Lowered {
                Flag::Lowered
            } else {
                self.buf.0.push('.');
                self.buf.0.push_str(right_text);
                Flag::Raised
            }
        } else if lflat.kind() == NodeKind::Atom {
            schemas::reset_key_buffer(&mut self.buf, ScratchCap(QUALIFY_SCRATCH_CAP));
            self.buf.0.push_str(schemas::flat_text(lflat, self.source));
            self.buf.0.push('.');
            self.buf.0.push_str(right_text);
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Process an `alias ...` directive call and update `self.env`.
    fn apply_alias_call(&mut self, call_node: ExNode) {
        let NodeSlot::Present(args_node) =
            schemas::child_by_kind(self.nodes, call_node, NodeKind::Arguments)
        else {
            return;
        };
        let Some(&aflat) = self.nodes.get(schemas::u32_to_usize(args_node.0)) else {
            return;
        };
        let a_end = u32::from(aflat.subtree_end());
        let mut first_two = FirstTwoArgs::None;
        let mut idx = args_node.0.saturating_add(1_u32);
        while idx < a_end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(idx)) else {
                break;
            };
            first_two = match first_two {
                FirstTwoArgs::None => FirstTwoArgs::One(ExNode(idx)),
                FirstTwoArgs::One(first) => FirstTwoArgs::Two(first, ExNode(idx)),
                FirstTwoArgs::Two(first, second) => {
                    first_two = FirstTwoArgs::Two(first, second);
                    break;
                }
            };
            idx = u32::from(cflat.subtree_end());
        }
        let (first, as_opt) = match first_two {
            FirstTwoArgs::None => return,
            FirstTwoArgs::One(first) => (first, ExAsOption::Absent),
            FirstTwoArgs::Two(first, second) => {
                let opt = if let Some(&sflat) = self.nodes.get(schemas::u32_to_usize(second.0))
                    && sflat.kind() == NodeKind::Keywords
                {
                    extract_as_option(self.nodes, second, self.source)
                } else {
                    ExAsOption::Absent
                };
                (first, opt)
            }
        };

        if let Some(&fflat) = self.nodes.get(schemas::u32_to_usize(first.0))
            && fflat.kind() == NodeKind::Dot
            && let (NodeSlot::Present(left), NodeSlot::Present(right)) = (
                schemas::child_by_field(self.nodes, first, Field::Left),
                schemas::child_by_field(self.nodes, first, Field::Right),
            )
            && let Some(&rflat) = self.nodes.get(schemas::u32_to_usize(right.0))
            && rflat.kind() == NodeKind::Tuple
        {
            if self.resolve_module_expr_into(left) == Flag::Raised {
                let prefix_len = self.buf.0.len();
                let r_end = u32::from(rflat.subtree_end());
                let mut elem_idx = right.0.saturating_add(1_u32);
                while elem_idx < r_end {
                    let Some(&eflat) = self.nodes.get(schemas::u32_to_usize(elem_idx)) else {
                        break;
                    };
                    if eflat.kind() == NodeKind::Alias {
                        self.buf.0.truncate(prefix_len);
                        if self.buf.0.capacity() > QUALIFY_SCRATCH_CAP {
                            self.buf.0.shrink_to(QUALIFY_SCRATCH_CAP);
                        }
                        self.buf.0.push('.');
                        self.buf.0.extend(
                            schemas::flat_text(eflat, self.source)
                                .chars()
                                .filter(|ch| !ch.is_whitespace()),
                        );
                        let full = ExSlice(self.buf.0.as_str());
                        self.env.add_alias(last_segment(full), full);
                    }
                    elem_idx = u32::from(eflat.subtree_end());
                }
            }
            return;
        }

        if self.resolve_module_expr_into(first) == Flag::Raised {
            let full = ExSlice(self.buf.0.as_str());
            let short = match as_opt {
                ExAsOption::Alias(name) => name,
                ExAsOption::Absent => last_segment(full),
            };
            self.env.add_alias(short, full);
        }
    }

    /// Resolve and record an `Alias` node.
    fn visit_alias(&mut self, node: ExNode) {
        let span = ExSpanKey::from(schemas::node_span(self.nodes, node));
        schemas::reset_key_buffer(&mut self.buf, ScratchCap(QUALIFY_SCRATCH_CAP));
        self.env.resolve_alias_into(
            ExSlice(schemas::node_text(self.nodes, node, self.source)),
            &mut self.buf,
        );
        if !self.buf.0.is_empty() {
            drop(
                self.out
                    .insert(span, ExQualifiedText(Box::from(self.buf.0.as_str()))),
            );
        }
    }

    /// Resolve and record a `Dot` node, then push its traversable children.
    fn visit_dot(&mut self, node: ExNode) {
        let span = ExSpanKey::from(schemas::node_span(self.nodes, node));
        if self.resolve_dot_into(node) == Flag::Raised {
            drop(
                self.out
                    .insert(span, ExQualifiedText(Box::from(self.buf.0.as_str()))),
            );
        }
        self.push_dot_children(node);
    }

    /// Resolve and record a `Call` node, signaling module entry when `callee` opens a module scope.
    fn visit_call(&mut self, node: ExNode) -> CallStepOutcome {
        let span = ExSpanKey::from(schemas::node_span(self.nodes, node));
        if let NodeSlot::Present(target) = schemas::child_by_field(self.nodes, node, Field::Target)
            && let Some(&tflat) = self.nodes.get(schemas::u32_to_usize(target.0))
        {
            if tflat.kind() == NodeKind::Dot {
                if self.resolve_dot_into(target) == Flag::Raised {
                    drop(
                        self.out
                            .insert(span, ExQualifiedText(Box::from(self.buf.0.as_str()))),
                    );
                }
            } else if tflat.kind() == NodeKind::Identifier {
                let callee = schemas::flat_text(tflat, self.source);
                if callee == KW_ALIAS {
                    self.apply_alias_call(node);
                }
                if self.env.is_local(ExSlice(callee)) == Flag::Lowered
                    && KERNEL_EXPORTS.binary_search(&callee).is_ok()
                {
                    schemas::reset_key_buffer(&mut self.buf, ScratchCap(QUALIFY_SCRATCH_CAP));
                    self.buf.0.push_str(KERNEL_MODULE);
                    self.buf.0.push('.');
                    self.buf.0.push_str(callee);
                    drop(
                        self.out
                            .insert(span, ExQualifiedText(Box::from(self.buf.0.as_str()))),
                    );
                }
                if matches!(callee, KW_DEFMODULE | KW_DEFPROTOCOL | KW_DEFIMPL) {
                    return CallStepOutcome::EnterModule;
                }
            } else {
                // Dynamic call target.
            }
        }
        self.push_children(node);
        CallStepOutcome::Done
    }

    /// Resolve and record an unshadowed `Kernel` `Identifier` node.
    fn visit_identifier(&mut self, node: ExNode) {
        let name = schemas::node_text(self.nodes, node, self.source);
        if self.env.is_local(ExSlice(name)) == Flag::Lowered
            && KERNEL_EXPORTS.binary_search(&name).is_ok()
        {
            let span = ExSpanKey::from(schemas::node_span(self.nodes, node));
            schemas::reset_key_buffer(&mut self.buf, ScratchCap(QUALIFY_SCRATCH_CAP));
            self.buf.0.push_str(KERNEL_MODULE);
            self.buf.0.push('.');
            self.buf.0.push_str(name);
            drop(
                self.out
                    .insert(span, ExQualifiedText(Box::from(self.buf.0.as_str()))),
            );
        }
    }

    /// Collect top-level `def`/`defp`/`defmacro`/`defmacrop` names in a `DoBlock` to shadow `Kernel`.
    fn hoist_module_defs(&mut self, do_block: ExNode) {
        let Some(&dflat) = self.nodes.get(schemas::u32_to_usize(do_block.0)) else {
            return;
        };
        let d_end = u32::from(dflat.subtree_end());
        let mut stmt_idx = do_block.0.saturating_add(1_u32);
        while stmt_idx < d_end {
            let Some(&sflat) = self.nodes.get(schemas::u32_to_usize(stmt_idx)) else {
                break;
            };
            let stmt = ExNode(stmt_idx);
            stmt_idx = u32::from(sflat.subtree_end());
            if sflat.kind() != NodeKind::Call {
                continue;
            }
            let NodeSlot::Present(target) =
                schemas::child_by_field(self.nodes, stmt, Field::Target)
            else {
                continue;
            };
            let Some(&tflat) = self.nodes.get(schemas::u32_to_usize(target.0)) else {
                continue;
            };
            if tflat.kind() != NodeKind::Identifier
                || !matches!(
                    schemas::flat_text(tflat, self.source),
                    KW_DEF | KW_DEFP | KW_DEFMACRO | KW_DEFMACROP | KW_DEFGUARD | KW_DEFGUARDP
                )
            {
                continue;
            }
            if let NodeSlot::Present(args) =
                schemas::child_by_kind(self.nodes, stmt, NodeKind::Arguments)
                && let NodeSlot::Present(first) = schemas::first_child(self.nodes, args)
                && let Some(&fflat) = self.nodes.get(schemas::u32_to_usize(first.0))
            {
                let head = if fflat.kind() == NodeKind::BinaryOperator {
                    match schemas::child_by_field(self.nodes, first, Field::Left) {
                        NodeSlot::Present(left) => left,
                        NodeSlot::Absent => first,
                    }
                } else {
                    first
                };
                if let Some(&hflat) = self.nodes.get(schemas::u32_to_usize(head.0)) {
                    if hflat.kind() == NodeKind::Identifier {
                        self.env
                            .add_local(ExSlice(schemas::flat_text(hflat, self.source)));
                    } else if hflat.kind() == NodeKind::Call
                        && let NodeSlot::Present(fn_name) =
                            schemas::child_by_field(self.nodes, head, Field::Target)
                        && let Some(&nflat) = self.nodes.get(schemas::u32_to_usize(fn_name.0))
                        && nflat.kind() == NodeKind::Identifier
                    {
                        self.env
                            .add_local(ExSlice(schemas::flat_text(nflat, self.source)));
                    } else {
                        // Non-identifier function head.
                    }
                }
            }
        }
    }

    /// Enter a `defmodule` / `defprotocol` / `defimpl` call with module-name tracking and scoped aliases.
    fn enter_module_call(&mut self, node: ExNode) {
        if let NodeSlot::Present(args) =
            schemas::child_by_kind(self.nodes, node, NodeKind::Arguments)
            && let NodeSlot::Present(first) = schemas::first_child(self.nodes, args)
            && let Some(&fflat) = self.nodes.get(schemas::u32_to_usize(first.0))
            && fflat.kind() == NodeKind::Alias
        {
            schemas::reset_key_buffer(&mut self.buf, ScratchCap(QUALIFY_SCRATCH_CAP));
            if let ModuleName::Present(parent) = self.env.current_module() {
                self.buf.0.push_str(parent.0);
                self.buf.0.push('.');
            }
            self.buf.0.extend(
                schemas::flat_text(fflat, self.source)
                    .chars()
                    .filter(|ch| !ch.is_whitespace()),
            );
            self.env
                .module_stack
                .push(ModulePath(Box::from(self.buf.0.as_str())));
            self.stack.push(QualifyStep::PopModule);
        }
        self.env.push_frame();
        self.stack.push(QualifyStep::PopFrame);
        if let NodeSlot::Present(do_block) =
            schemas::child_by_kind(self.nodes, node, NodeKind::DoBlock)
        {
            self.hoist_module_defs(do_block);
        }
        self.push_children(node);
    }

    /// Push direct children of a `Dot` node in reverse order, skipping member-name `right` identifier.
    fn push_dot_children(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let base = self.stack.len();
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if !(cflat.kind() == NodeKind::Identifier && cflat.field() == Field::Right) {
                self.stack.push(QualifyStep::Visit(ExNode(child)));
            }
            child = u32::from(cflat.subtree_end());
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push all direct AST children of `node` onto `self.stack` in reverse grammar order.
    fn push_children(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let base = self.stack.len();
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            self.stack.push(QualifyStep::Visit(ExNode(child)));
            child = u32::from(cflat.subtree_end());
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }
}
