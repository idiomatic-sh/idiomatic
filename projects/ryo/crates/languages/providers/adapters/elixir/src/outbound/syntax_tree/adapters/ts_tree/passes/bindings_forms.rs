//! Single-worklist Elixir special-form scope handlers (`defmodule`, `def`, `alias`, `case`, `cond`, `with`, `for`).

use super::super::constants::{
    AS_OPTION_KEY, KW_DEF, KW_DEFGUARD, KW_DEFGUARDP, KW_DEFMACRO, KW_DEFMACROP, KW_DEFP,
};
use super::super::schemas;
use super::super::types::{
    ExBindingCategory, ExNode, ExScopeAction, ExSlice, ExSourceText, NodeSlot, ScopeSeq,
};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::lexical_scope::schema::NamespaceId;
use ryo_language::{ByteSpan, Offset};
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Lexical value/variable namespace for Elixir bindings.
pub(super) const EX_VAR_NS: NamespaceId = NamespaceId(0);
/// Module function and alias/import/require/use namespace for Elixir bindings.
pub(super) const EX_MOD_NS: NamespaceId = NamespaceId(1);

/// Closed result of inspecting an `as:` alias option in a directive call.
#[derive(Clone, Copy)]
pub(super) enum ExAliasOverride {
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

/// Anchor selection for pattern-bound variables.
#[derive(Clone, Copy)]
pub(super) enum ExPatternAnchor {
    /// Use each bound identifier node itself as its declaration anchor.
    SelfNode,
    /// Use the enclosing declaration node (`BinaryOperator` match or generator) as the anchor.
    Enclosing(ExNode),
}

/// Dispatch action applied to each direct child yielded by `ExWorkStep::Children`.
#[derive(Clone, Copy)]
pub(super) enum SiblingDispatch {
    /// Visit every direct AST child in lexical order.
    Visit,
    /// Visit every direct AST child of a `Dot` node except the member-name `right` identifier.
    Dot,
    /// Declare pattern bindings inside every direct AST child.
    Pattern {
        /// Anchor selection mode for bound identifiers.
        anchor_mode: ExPatternAnchor,
        /// Binding category for bound identifiers.
        category: ExBindingCategory,
    },
    /// Visit children of an `AnonymousFunction`, scoping each `StabClause`.
    AnonFn,
    /// Hoist module-level `def*` declarations from a module `DoBlock`.
    HoistModuleDefs,
    /// Visit `Arguments` and `DoBlock` children of a `def*` function definition.
    FnDef,
    /// Visit the first argument (head + optional `when` guard) of a `def*` call; subsequent args use `Visit`.
    FnFirstArg,
    /// Visit `Arguments` and `DoBlock` children of `case`/`cond`/`receive`/`try`.
    ClauseForm(ClauseFormKind),
    /// Visit `StabClause`, sub-clause blocks, and expressions inside a clause `DoBlock`.
    ClauseDoBlock(ClauseFormKind),
    /// Visit `StabClause` and expressions inside an `else`/`rescue`/`catch`/`after` block.
    SubClauseBlock,
    /// Visit `Arguments` and `DoBlock` children of `if`/`unless`.
    BranchForm,
    /// Visit `do` expressions and scoped `ElseBlock` inside an `if`/`unless` `DoBlock`.
    BranchDoBlock,
    /// Visit `Arguments` and `DoBlock` children of `with`/`for`.
    GeneratorForm,
    /// Visit sequential `<-` generator clauses inside `with`/`for` `Arguments`.
    GeneratorArgs,
    /// Visit expressions and `ElseBlock` clauses inside `with`/`for` `DoBlock`.
    GeneratorDoBlock,
    /// Declare alias bindings for every `Alias` element inside a multi-alias `Tuple`.
    DirectiveAliasTuple {
        /// Owning directive `Call` node used as the declaration anchor.
        call: ExNode,
    },
}

/// One pending work item for single-worklist iterative Elixir lexical-scope traversal.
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
    /// Advance through direct AST children `[next, end)` in forward grammar order.
    Children {
        /// Next direct child handle to process.
        next: ExNode,
        /// Exclusive subtree-end sentinel for the enclosing parent.
        end: ExNode,
        /// Dispatch rule for each yielded direct child.
        dispatch: SiblingDispatch,
    },
    /// Scan keyword pairs in a directive call's `Keywords` node for an `as: Alias` override.
    DirectiveAsScan {
        /// Owning directive `Call` node.
        call: ExNode,
        /// First argument of the directive call.
        first: ExNode,
        /// Next direct child inside the `Keywords` container.
        next_pair: ExNode,
        /// Exclusive subtree-end sentinel for the `Keywords` container.
        end: ExNode,
        /// Latest matching `as: Alias` node found so far.
        found: ExAliasOverride,
    },
    /// Push a lexical scope frame for `node`.
    EnterScope(ExNode),
    /// Pop the innermost lexical scope frame.
    ExitScope,
}

/// Pure single-worklist Elixir scope collector emitting `ExScopeAction` records.
pub(super) struct ExScopePass<'ast> {
    /// Flat preorder Elixir AST nodes.
    pub(super) nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    /// Parallel 1-to-1 operator tags.
    pub(super) operators: &'ast [ElixirOperator],
    /// Source text.
    pub(super) source: ExSourceText<'ast>,
    /// Spans already bound to a scope frame.
    pub(super) scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    pub(super) synth_scope: ScopeSeq,
    /// Explicit heap-allocated worklist stack for iterative AST traversal.
    pub(super) work: Vec<ExWorkStep>,
    /// Recorded lexical-scope operations replayed into `LexicalScopeServicePort`.
    pub(super) actions: Vec<ExScopeAction<'ast>>,
}

impl<'ast> ExScopePass<'ast> {
    /// Enqueue all direct AST children of `node` under `dispatch` in forward grammar order.
    pub(super) fn push_children(&mut self, node: ExNode, dispatch: SiblingDispatch) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let first = node.0.saturating_add(1_u32);
        let end = u32::from(flat.subtree_end());
        if first < end {
            self.work.push(ExWorkStep::Children {
                next: ExNode(first),
                end: ExNode(end),
                dispatch,
            });
        }
    }

    /// Record a `PushScope` action for `node`, synthesizing a unique span if `raw_span` collided.
    pub(super) fn enter_scope(&mut self, node: ExNode) {
        let raw_span = schemas::node_span(self.nodes, node);
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = ScopeSeq(self.synth_scope.0.saturating_add(1_u32));
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope.0)),
                end: Offset::from(u32::MAX),
            }
        };
        self.actions.push(ExScopeAction::PushScope(scope_span));
    }

    /// Record a `Declare` action in `namespace` at the current scope.
    pub(super) fn declare(
        &mut self,
        namespace: NamespaceId,
        name: ExSlice<'ast>,
        decl_span: ByteSpan,
        anchor: ExNode,
        category: ExBindingCategory,
    ) {
        let node_span = schemas::node_span(self.nodes, anchor);
        self.actions.push(ExScopeAction::Declare {
            namespace,
            name,
            decl_span,
            node_span,
            anchor,
            category,
        });
    }

    /// Push a pattern-binding `StabClause` (`pat [when guard] -> body`) onto the LIFO stack.
    pub(super) fn push_pattern_stab_clause(&mut self, clause: ExNode, category: ExBindingCategory) {
        self.work.push(ExWorkStep::ExitScope);
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Visit(right));
        }
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Left)
            && let Some(&lflat) = self.nodes.get(schemas::u32_to_usize(left.0))
        {
            if lflat.kind() == ElixirNodeKind::BinaryOperator
                && schemas::node_op(self.operators, left) == ElixirOperator::When
            {
                if let NodeSlot::Present(guard) =
                    schemas::child_by_field(self.nodes, left, ElixirField::Right)
                {
                    self.work.push(ExWorkStep::Visit(guard));
                }
                if let NodeSlot::Present(pat) =
                    schemas::child_by_field(self.nodes, left, ElixirField::Left)
                {
                    self.work.push(ExWorkStep::Pattern {
                        node: pat,
                        anchor_mode: ExPatternAnchor::SelfNode,
                        category,
                    });
                }
            } else {
                self.work.push(ExWorkStep::Pattern {
                    node: left,
                    anchor_mode: ExPatternAnchor::SelfNode,
                    category,
                });
            }
        }
        self.work.push(ExWorkStep::EnterScope(clause));
    }

    /// Push a `cond` `StabClause` (where `left` is an expression) onto the LIFO stack.
    fn push_cond_stab_clause(&mut self, clause: ExNode) {
        self.work.push(ExWorkStep::ExitScope);
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Visit(right));
        }
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, clause, ElixirField::Left)
        {
            self.work.push(ExWorkStep::Visit(left));
        }
        self.work.push(ExWorkStep::EnterScope(clause));
    }

    /// Visit `defmodule` / `defprotocol` / `defimpl` with its own module scope and hoisted defs.
    pub(super) fn visit_module_def(&mut self, node: ExNode) {
        self.enter_scope(node);
        self.work.push(ExWorkStep::ExitScope);
        self.push_children(node, SiblingDispatch::Visit);
        if let NodeSlot::Present(do_block) =
            schemas::child_by_kind(self.nodes, node, ElixirNodeKind::DoBlock)
        {
            self.push_children(do_block, SiblingDispatch::HoistModuleDefs);
        }
    }

    /// Visit `def` / `defp` / `defmacro` / `defmacrop` / `defguard` / `defguardp`.
    pub(super) fn visit_function_def(&mut self, node: ExNode) {
        self.enter_scope(node);
        self.work.push(ExWorkStep::ExitScope);
        self.push_children(node, SiblingDispatch::FnDef);
    }

    /// Visit `alias` / `import` / `require` / `use` and record module alias bindings in `EX_MOD_NS`.
    pub(super) fn visit_directive_call(&mut self, node: ExNode) {
        let NodeSlot::Present(args) =
            schemas::child_by_kind(self.nodes, node, ElixirNodeKind::Arguments)
        else {
            return;
        };
        let Some(&aflat) = self.nodes.get(schemas::u32_to_usize(args.0)) else {
            return;
        };
        let NodeSlot::Present(first) = schemas::first_child(self.nodes, args) else {
            return;
        };
        let Some(&fflat) = self.nodes.get(schemas::u32_to_usize(first.0)) else {
            return;
        };
        if fflat.subtree_end() < aflat.subtree_end() {
            let second = ExNode(u32::from(fflat.subtree_end()));
            if let Some(&sflat) = self.nodes.get(schemas::u32_to_usize(second.0))
                && sflat.kind() == ElixirNodeKind::Keywords
            {
                let first_pair = second.0.saturating_add(1_u32);
                let kw_end = u32::from(sflat.subtree_end());
                if first_pair < kw_end {
                    self.work.push(ExWorkStep::DirectiveAsScan {
                        call: node,
                        first,
                        next_pair: ExNode(first_pair),
                        end: ExNode(kw_end),
                        found: ExAliasOverride::Absent,
                    });
                    return;
                }
            }
        }
        self.declare_directive_target(node, first);
    }

    /// Advance one keyword pair in a directive call's `Keywords` scan for `as: Alias`.
    pub(super) fn step_directive_as_scan(
        &mut self,
        call: ExNode,
        first: ExNode,
        next_pair: ExNode,
        end: ExNode,
        mut found: ExAliasOverride,
    ) {
        let Some(&pflat) = self.nodes.get(schemas::u32_to_usize(next_pair.0)) else {
            self.finish_directive_as_scan(call, first, found);
            return;
        };
        if pflat.kind() == ElixirNodeKind::Pair
            && let NodeSlot::Present(key_node) =
                schemas::child_by_field(self.nodes, next_pair, ElixirField::Key)
            && schemas::node_text(self.nodes, key_node, self.source)
                .trim_end()
                .strip_suffix(':')
                == Some(AS_OPTION_KEY)
            && let NodeSlot::Present(val_node) =
                schemas::child_by_field(self.nodes, next_pair, ElixirField::Value)
            && let Some(&vflat) = self.nodes.get(schemas::u32_to_usize(val_node.0))
            && vflat.kind() == ElixirNodeKind::Alias
        {
            found = ExAliasOverride::Alias(val_node);
        }
        let next_sibling = u32::from(pflat.subtree_end());
        if next_sibling < end.0 {
            self.work.push(ExWorkStep::DirectiveAsScan {
                call,
                first,
                next_pair: ExNode(next_sibling),
                end,
                found,
            });
        } else {
            self.finish_directive_as_scan(call, first, found);
        }
    }

    /// Finalize a directive `as:` scan, declaring either the override or the default module target.
    fn finish_directive_as_scan(&mut self, call: ExNode, first: ExNode, found: ExAliasOverride) {
        if let ExAliasOverride::Alias(as_node) = found {
            let short = schemas::node_text(self.nodes, as_node, self.source);
            let span = schemas::node_span(self.nodes, as_node);
            self.declare(
                EX_MOD_NS,
                ExSlice(short),
                span,
                call,
                ExBindingCategory::Alias,
            );
            return;
        }
        self.declare_directive_target(call, first);
    }

    /// Declare the default single-alias or multi-alias tuple target of a directive call.
    fn declare_directive_target(&mut self, call: ExNode, first: ExNode) {
        let Some(&fflat) = self.nodes.get(schemas::u32_to_usize(first.0)) else {
            return;
        };
        if fflat.kind() == ElixirNodeKind::Alias {
            let raw = schemas::flat_text(fflat, self.source);
            let short = raw.rsplit('.').next().unwrap_or(raw).trim();
            let span = schemas::flat_span(fflat);
            self.declare(
                EX_MOD_NS,
                ExSlice(short),
                span,
                call,
                ExBindingCategory::Alias,
            );
            return;
        }
        if fflat.kind() == ElixirNodeKind::Dot
            && let NodeSlot::Present(right) =
                schemas::child_by_field(self.nodes, first, ElixirField::Right)
            && let Some(&rflat) = self.nodes.get(schemas::u32_to_usize(right.0))
            && rflat.kind() == ElixirNodeKind::Tuple
        {
            self.push_children(right, SiblingDispatch::DirectiveAliasTuple { call });
        }
    }

    /// Visit `case` / `cond` / `receive` / `try` blocks with scoped stab clauses.
    pub(super) fn visit_clause_form(&mut self, node: ExNode, form_kind: ClauseFormKind) {
        self.push_children(node, SiblingDispatch::ClauseForm(form_kind));
    }

    /// Visit `if` and `unless` forms with lexical scopes per `do` and `else` branch.
    pub(super) fn visit_branch_form(&mut self, node: ExNode) {
        self.push_children(node, SiblingDispatch::BranchForm);
    }

    /// Visit `with` and `for` forms with sequential `<-` generator bindings.
    pub(super) fn visit_generator_form(&mut self, node: ExNode) {
        self.enter_scope(node);
        self.work.push(ExWorkStep::ExitScope);
        self.push_children(node, SiblingDispatch::GeneratorForm);
    }

    /// Process one direct child yielded by `ExWorkStep::Children` under `dispatch`.
    pub(super) fn dispatch_child(
        &mut self,
        child: ExNode,
        cflat: FlatNode<ElixirNodeKind, ElixirField>,
        dispatch: SiblingDispatch,
    ) {
        match dispatch {
            SiblingDispatch::Visit => self.work.push(ExWorkStep::Visit(child)),
            SiblingDispatch::Dot => {
                if !(cflat.kind() == ElixirNodeKind::Identifier
                    && cflat.field() == ElixirField::Right)
                {
                    self.work.push(ExWorkStep::Visit(child));
                }
            }
            SiblingDispatch::Pattern {
                anchor_mode,
                category,
            } => self.work.push(ExWorkStep::Pattern {
                node: child,
                anchor_mode,
                category,
            }),
            SiblingDispatch::AnonFn => {
                if cflat.kind() == ElixirNodeKind::StabClause {
                    self.push_pattern_stab_clause(child, ExBindingCategory::Parameter);
                } else {
                    self.work.push(ExWorkStep::Visit(child));
                }
            }
            SiblingDispatch::HoistModuleDefs => self.hoist_one_module_stmt(child, cflat),
            SiblingDispatch::FnDef => {
                if cflat.kind() == ElixirNodeKind::Arguments {
                    self.push_children(child, SiblingDispatch::FnFirstArg);
                } else if cflat.kind() == ElixirNodeKind::DoBlock {
                    self.push_children(child, SiblingDispatch::Visit);
                } else {
                    // Non-argument, non-do-block child.
                }
            }
            SiblingDispatch::FnFirstArg => self.step_fn_first_arg(child, cflat),
            SiblingDispatch::ClauseForm(form_kind) => {
                if cflat.kind() == ElixirNodeKind::Arguments {
                    self.push_children(child, SiblingDispatch::Visit);
                } else if cflat.kind() == ElixirNodeKind::DoBlock {
                    self.push_children(child, SiblingDispatch::ClauseDoBlock(form_kind));
                } else {
                    // Non-argument, non-do-block child.
                }
            }
            SiblingDispatch::ClauseDoBlock(form_kind) => {
                self.step_clause_do_child(child, cflat, form_kind);
            }
            SiblingDispatch::SubClauseBlock => {
                if cflat.kind() == ElixirNodeKind::StabClause {
                    self.push_pattern_stab_clause(child, ExBindingCategory::Variable);
                } else {
                    self.work.push(ExWorkStep::Visit(child));
                }
            }
            SiblingDispatch::BranchForm => {
                if cflat.kind() == ElixirNodeKind::Arguments {
                    self.push_children(child, SiblingDispatch::Visit);
                } else if cflat.kind() == ElixirNodeKind::DoBlock {
                    self.work.push(ExWorkStep::ExitScope);
                    self.push_children(child, SiblingDispatch::BranchDoBlock);
                    self.work.push(ExWorkStep::EnterScope(child));
                } else {
                    // Non-argument, non-do-block child.
                }
            }
            SiblingDispatch::BranchDoBlock => {
                if cflat.kind() == ElixirNodeKind::ElseBlock {
                    self.work.push(ExWorkStep::ExitScope);
                    self.push_children(child, SiblingDispatch::Visit);
                    self.work.push(ExWorkStep::EnterScope(child));
                } else {
                    self.work.push(ExWorkStep::Visit(child));
                }
            }
            SiblingDispatch::GeneratorForm => {
                if cflat.kind() == ElixirNodeKind::Arguments {
                    self.push_children(child, SiblingDispatch::GeneratorArgs);
                } else if cflat.kind() == ElixirNodeKind::DoBlock {
                    self.push_children(child, SiblingDispatch::GeneratorDoBlock);
                } else {
                    // Non-argument, non-do-block child.
                }
            }
            SiblingDispatch::GeneratorArgs => self.step_generator_arg(child, cflat),
            SiblingDispatch::GeneratorDoBlock => {
                if cflat.kind() == ElixirNodeKind::ElseBlock {
                    self.push_children(child, SiblingDispatch::SubClauseBlock);
                } else {
                    self.work.push(ExWorkStep::Visit(child));
                }
            }
            SiblingDispatch::DirectiveAliasTuple { call } => {
                if cflat.kind() == ElixirNodeKind::Alias {
                    let raw = schemas::flat_text(cflat, self.source);
                    let short = raw.rsplit('.').next().unwrap_or(raw).trim();
                    let span = schemas::flat_span(cflat);
                    self.declare(
                        EX_MOD_NS,
                        ExSlice(short),
                        span,
                        call,
                        ExBindingCategory::Alias,
                    );
                }
            }
        }
    }

    /// Hoist one top-level `def*` statement inside a module `DoBlock` into `EX_MOD_NS`.
    fn hoist_one_module_stmt(
        &mut self,
        stmt: ExNode,
        sflat: FlatNode<ElixirNodeKind, ElixirField>,
    ) {
        if sflat.kind() != ElixirNodeKind::Call {
            return;
        }
        let NodeSlot::Present(target) =
            schemas::child_by_field(self.nodes, stmt, ElixirField::Target)
        else {
            return;
        };
        let Some(&tflat) = self.nodes.get(schemas::u32_to_usize(target.0)) else {
            return;
        };
        if tflat.kind() != ElixirNodeKind::Identifier
            || !matches!(
                schemas::flat_text(tflat, self.source),
                KW_DEF | KW_DEFP | KW_DEFMACRO | KW_DEFMACROP | KW_DEFGUARD | KW_DEFGUARDP
            )
        {
            return;
        }
        let NodeSlot::Present(args) =
            schemas::child_by_kind(self.nodes, stmt, ElixirNodeKind::Arguments)
        else {
            return;
        };
        let NodeSlot::Present(first) = schemas::first_child(self.nodes, args) else {
            return;
        };
        let Some(&fflat) = self.nodes.get(schemas::u32_to_usize(first.0)) else {
            return;
        };
        let head = if fflat.kind() == ElixirNodeKind::BinaryOperator {
            match schemas::child_by_field(self.nodes, first, ElixirField::Left) {
                NodeSlot::Present(left) => left,
                NodeSlot::Absent => first,
            }
        } else {
            first
        };
        let Some(&hflat) = self.nodes.get(schemas::u32_to_usize(head.0)) else {
            return;
        };
        let name_node = if hflat.kind() == ElixirNodeKind::Identifier {
            NodeSlot::Present(head)
        } else if hflat.kind() == ElixirNodeKind::Call {
            match schemas::child_by_field(self.nodes, head, ElixirField::Target) {
                NodeSlot::Present(callee)
                    if self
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
            let name = schemas::node_text(self.nodes, ident, self.source);
            let decl_span = schemas::node_span(self.nodes, ident);
            self.declare(
                EX_MOD_NS,
                ExSlice(name),
                decl_span,
                stmt,
                ExBindingCategory::Function,
            );
        }
    }

    /// Process the first argument (head + optional `when` guard) of a `def*` call.
    fn step_fn_first_arg(&mut self, arg: ExNode, arg_flat: FlatNode<ElixirNodeKind, ElixirField>) {
        let (head, guard_slot) = if arg_flat.kind() == ElixirNodeKind::BinaryOperator
            && schemas::node_op(self.operators, arg) == ElixirOperator::When
        {
            let left = match schemas::child_by_field(self.nodes, arg, ElixirField::Left) {
                NodeSlot::Present(lhs) => lhs,
                NodeSlot::Absent => arg,
            };
            (
                left,
                schemas::child_by_field(self.nodes, arg, ElixirField::Right),
            )
        } else {
            (arg, NodeSlot::Absent)
        };
        if let NodeSlot::Present(guard) = guard_slot {
            self.work.push(ExWorkStep::Visit(guard));
        }
        if let Some(&hflat) = self.nodes.get(schemas::u32_to_usize(head.0))
            && hflat.kind() == ElixirNodeKind::Call
            && let NodeSlot::Present(params) =
                schemas::child_by_kind(self.nodes, head, ElixirNodeKind::Arguments)
        {
            self.work.push(ExWorkStep::Pattern {
                node: params,
                anchor_mode: ExPatternAnchor::SelfNode,
                category: ExBindingCategory::Parameter,
            });
        }
    }

    /// Process one child inside a `case`/`cond`/`receive`/`try` `DoBlock`.
    fn step_clause_do_child(
        &mut self,
        child: ExNode,
        cflat: FlatNode<ElixirNodeKind, ElixirField>,
        form_kind: ClauseFormKind,
    ) {
        if cflat.kind() == ElixirNodeKind::StabClause {
            match form_kind {
                ClauseFormKind::Cond => self.push_cond_stab_clause(child),
                ClauseFormKind::Pattern => {
                    self.push_pattern_stab_clause(child, ExBindingCategory::Variable);
                }
            }
        } else if matches!(
            cflat.kind(),
            ElixirNodeKind::ElseBlock
                | ElixirNodeKind::RescueBlock
                | ElixirNodeKind::CatchBlock
                | ElixirNodeKind::AfterBlock
        ) {
            self.push_children(child, SiblingDispatch::SubClauseBlock);
        } else {
            self.work.push(ExWorkStep::Visit(child));
        }
    }

    /// Process one clause inside `with`/`for` `Arguments`, evaluating RHS before binding LHS.
    fn step_generator_arg(&mut self, clause: ExNode, cflat: FlatNode<ElixirNodeKind, ElixirField>) {
        if cflat.kind() == ElixirNodeKind::BinaryOperator
            && schemas::node_op(self.operators, clause) == ElixirOperator::LeftArrow
        {
            if let NodeSlot::Present(lhs) =
                schemas::child_by_field(self.nodes, clause, ElixirField::Left)
            {
                self.work.push(ExWorkStep::Pattern {
                    node: lhs,
                    anchor_mode: ExPatternAnchor::Enclosing(clause),
                    category: ExBindingCategory::Generator,
                });
            }
            if let NodeSlot::Present(rhs) =
                schemas::child_by_field(self.nodes, clause, ElixirField::Right)
            {
                self.work.push(ExWorkStep::Visit(rhs));
            }
        } else {
            self.work.push(ExWorkStep::Visit(clause));
        }
    }
}
