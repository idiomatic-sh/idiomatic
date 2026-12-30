//! Lazy per-file Elixir lexical scope action pass over `&[FlatNode<ElixirNodeKind, ElixirField>]`.

use super::super::constants::{
    KERNEL_EXPORTS, KW_ALIAS, KW_CASE, KW_COND, KW_DEF, KW_DEFGUARD, KW_DEFGUARDP, KW_DEFIMPL,
    KW_DEFMACRO, KW_DEFMACROP, KW_DEFMODULE, KW_DEFP, KW_DEFPROTOCOL, KW_FOR, KW_IF, KW_IMPORT,
    KW_RECEIVE, KW_REQUIRE, KW_TRY, KW_UNLESS, KW_USE, KW_WITH, WILDCARD_IDENT,
};
use super::super::schemas;
use super::super::types::{
    ExBindingCategory, ExNode, ExScopeAction, ExSlice, ExSourceText, NodeSlot, ScopeSeq,
};
use super::bindings_forms::{
    ClauseFormKind, EX_MOD_NS, EX_VAR_NS, ExPatternAnchor, ExScopePass, ExWorkStep, SiblingDispatch,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::Flag;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Collect pure Elixir lexical-scope actions for `nodes` in single-worklist O(N) traversal.
pub(in super::super) fn collect_scope_actions<'ast>(
    nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    operators: &'ast [ElixirOperator],
    source: ExSourceText<'ast>,
) -> Vec<ExScopeAction<'ast>> {
    let root = ExNode(0_u32);
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([schemas::node_span(nodes, root)]);
    let mut pass = ExScopePass {
        nodes,
        operators,
        source,
        scope_spans,
        synth_scope: ScopeSeq(0_u32),
        work: Vec::new(),
        actions: Vec::new(),
    };
    pass.push_children(root, SiblingDispatch::Visit);
    pass.run();
    pass.actions
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
///
/// Uses a single flat preorder `subtree_end` descent in O(depth + sibling-skips).
pub(in super::super) fn push_ancestors(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    target: ExNode,
    ancestors: &mut Vec<ExNode>,
) {
    if target.0 == 0_u32 {
        return;
    }
    let mut idx = 0_u32;
    while idx < target.0 {
        let Some(&flat) = nodes.get(schemas::u32_to_usize(idx)) else {
            break;
        };
        let end = u32::from(flat.subtree_end());
        if target.0 < end {
            ancestors.push(ExNode(idx));
            idx = idx.saturating_add(1_u32);
        } else {
            if end <= idx {
                break;
            }
            idx = end;
        }
    }
}

impl ExScopePass<'_> {
    /// Drain the explicit worklist stack in Elixir lexical scope order.
    fn run(&mut self) {
        while let Some(step) = self.work.pop() {
            match step {
                ExWorkStep::EnterScope(node) => self.enter_scope(node),
                ExWorkStep::ExitScope => self.actions.push(ExScopeAction::PopScope),
                ExWorkStep::Pattern {
                    node,
                    anchor_mode,
                    category,
                } => self.step_pattern(node, anchor_mode, category),
                ExWorkStep::Visit(node) => self.step_visit(node),
                ExWorkStep::Children {
                    next,
                    end,
                    dispatch,
                } => {
                    let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(next.0)) else {
                        continue;
                    };
                    let next_sibling = u32::from(cflat.subtree_end());
                    if next_sibling < end.0 {
                        let next_dispatch = match dispatch {
                            SiblingDispatch::FnFirstArg => SiblingDispatch::Visit,
                            other @ (SiblingDispatch::Visit
                            | SiblingDispatch::Dot
                            | SiblingDispatch::Pattern { .. }
                            | SiblingDispatch::AnonFn
                            | SiblingDispatch::HoistModuleDefs
                            | SiblingDispatch::FnDef
                            | SiblingDispatch::ClauseForm(_)
                            | SiblingDispatch::ClauseDoBlock(_)
                            | SiblingDispatch::SubClauseBlock
                            | SiblingDispatch::BranchForm
                            | SiblingDispatch::BranchDoBlock
                            | SiblingDispatch::GeneratorForm
                            | SiblingDispatch::GeneratorArgs
                            | SiblingDispatch::GeneratorDoBlock
                            | SiblingDispatch::DirectiveAliasTuple { .. }) => other,
                        };
                        self.work.push(ExWorkStep::Children {
                            next: ExNode(next_sibling),
                            end,
                            dispatch: next_dispatch,
                        });
                    }
                    self.dispatch_child(next, cflat, dispatch);
                }
                ExWorkStep::DirectiveAsScan {
                    call,
                    first,
                    next_pair,
                    end,
                    found,
                } => self.step_directive_as_scan(call, first, next_pair, end, found),
            }
        }
    }

    /// Record a variable read occurrence at `node`.
    fn record_read(&mut self, node: ExNode) {
        let span = schemas::node_span(self.nodes, node);
        let name = schemas::node_text(self.nodes, node, self.source);
        if name == WILDCARD_IDENT {
            return;
        }
        let builtin = if KERNEL_EXPORTS.binary_search(&name).is_ok() {
            BuiltinStatus::Builtin
        } else {
            BuiltinStatus::User
        };
        self.actions.push(ExScopeAction::RecordRef {
            namespace: EX_VAR_NS,
            name: ExSlice(name),
            span,
            access: BindingAccess::Read,
            builtin,
        });
    }

    /// Process one pattern node and enqueue its sub-patterns or pinned expressions onto `self.work`.
    fn step_pattern(
        &mut self,
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        match flat.kind() {
            ElixirNodeKind::Identifier => {
                let name = schemas::flat_text(flat, self.source);
                if !name.is_empty() && name != WILDCARD_IDENT {
                    let span = schemas::flat_span(flat);
                    let anchor = match anchor_mode {
                        ExPatternAnchor::SelfNode => node,
                        ExPatternAnchor::Enclosing(enclosing) => enclosing,
                    };
                    self.declare(EX_VAR_NS, ExSlice(name), span, anchor, category);
                }
            }
            ElixirNodeKind::UnaryOperator => {
                self.step_unary_pattern(node, anchor_mode, category);
            }
            ElixirNodeKind::BinaryOperator => {
                self.step_binary_pattern(node, anchor_mode, category);
            }
            ElixirNodeKind::Pair => {
                if let NodeSlot::Present(val) =
                    schemas::child_by_field(self.nodes, node, ElixirField::Value)
                {
                    self.work.push(ExWorkStep::Pattern {
                        node: val,
                        anchor_mode,
                        category,
                    });
                }
            }
            ElixirNodeKind::Struct
            | ElixirNodeKind::Alias
            | ElixirNodeKind::Atom
            | ElixirNodeKind::Integer
            | ElixirNodeKind::Float
            | ElixirNodeKind::Char
            | ElixirNodeKind::Boolean
            | ElixirNodeKind::Nil
            | ElixirNodeKind::String
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::Sigil
            | ElixirNodeKind::Dot
            | ElixirNodeKind::Call => {}
            ElixirNodeKind::Source
            | ElixirNodeKind::AccessCall
            | ElixirNodeKind::AfterBlock
            | ElixirNodeKind::AnonymousFunction
            | ElixirNodeKind::Arguments
            | ElixirNodeKind::Bitstring
            | ElixirNodeKind::Block
            | ElixirNodeKind::Body
            | ElixirNodeKind::CatchBlock
            | ElixirNodeKind::DoBlock
            | ElixirNodeKind::ElseBlock
            | ElixirNodeKind::EscapeSequence
            | ElixirNodeKind::Interpolation
            | ElixirNodeKind::Keyword
            | ElixirNodeKind::Keywords
            | ElixirNodeKind::List
            | ElixirNodeKind::Map
            | ElixirNodeKind::MapContent
            | ElixirNodeKind::OperatorIdentifier
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedContent
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::RescueBlock
            | ElixirNodeKind::SigilModifiers
            | ElixirNodeKind::SigilName
            | ElixirNodeKind::StabClause
            | ElixirNodeKind::Tuple => {
                self.push_children(
                    node,
                    SiblingDispatch::Pattern {
                        anchor_mode,
                        category,
                    },
                );
            }
        }
    }

    /// Handle a unary operator (`^`, `@`, or sign) inside a pattern.
    fn step_unary_pattern(
        &mut self,
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let op = schemas::node_op(self.operators, node);
        if op == ElixirOperator::Caret {
            if let NodeSlot::Present(operand) =
                schemas::child_by_field(self.nodes, node, ElixirField::Operand)
            {
                self.work.push(ExWorkStep::Visit(operand));
            }
            return;
        }
        if op == ElixirOperator::At {
            return;
        }
        if let NodeSlot::Present(operand) =
            schemas::child_by_field(self.nodes, node, ElixirField::Operand)
        {
            self.work.push(ExWorkStep::Pattern {
                node: operand,
                anchor_mode,
                category,
            });
        }
    }

    /// Handle a binary operator (`\\`, `::`, `in`, or match/cons/concat) inside a pattern.
    fn step_binary_pattern(
        &mut self,
        node: ExNode,
        anchor_mode: ExPatternAnchor,
        category: ExBindingCategory,
    ) {
        let op = schemas::node_op(self.operators, node);
        if op == ElixirOperator::Default {
            if let NodeSlot::Present(left) =
                schemas::child_by_field(self.nodes, node, ElixirField::Left)
            {
                self.work.push(ExWorkStep::Pattern {
                    node: left,
                    anchor_mode,
                    category,
                });
            }
            if let NodeSlot::Present(right) =
                schemas::child_by_field(self.nodes, node, ElixirField::Right)
            {
                self.work.push(ExWorkStep::Visit(right));
            }
            return;
        }
        if matches!(op, ElixirOperator::DoubleColon | ElixirOperator::In) {
            if let NodeSlot::Present(left) =
                schemas::child_by_field(self.nodes, node, ElixirField::Left)
            {
                self.work.push(ExWorkStep::Pattern {
                    node: left,
                    anchor_mode,
                    category,
                });
            }
            return;
        }
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, node, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Pattern {
                node: right,
                anchor_mode,
                category,
            });
        }
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, node, ElixirField::Left)
        {
            self.work.push(ExWorkStep::Pattern {
                node: left,
                anchor_mode,
                category,
            });
        }
    }

    /// Process one AST node in Elixir lexical scope order and enqueue child work onto `self.work`.
    fn step_visit(&mut self, node: ExNode) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        match flat.kind() {
            ElixirNodeKind::Call => self.step_call(node),
            ElixirNodeKind::AnonymousFunction => {
                self.push_children(node, SiblingDispatch::AnonFn);
            }
            ElixirNodeKind::BinaryOperator if self.step_binary_operator(node) == Flag::Raised => {}
            ElixirNodeKind::Dot => {
                self.push_children(node, SiblingDispatch::Dot);
            }
            ElixirNodeKind::Identifier => self.record_read(node),
            ElixirNodeKind::Alias => {
                let span = schemas::flat_span(flat);
                let name = schemas::flat_text(flat, self.source);
                let first = name.split('.').next().unwrap_or(name).trim();
                self.actions.push(ExScopeAction::RecordRef {
                    namespace: EX_MOD_NS,
                    name: ExSlice(first),
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::User,
                });
            }
            ElixirNodeKind::Integer
            | ElixirNodeKind::Float
            | ElixirNodeKind::Char
            | ElixirNodeKind::Boolean
            | ElixirNodeKind::Nil
            | ElixirNodeKind::Atom
            | ElixirNodeKind::Keyword
            | ElixirNodeKind::QuotedContent
            | ElixirNodeKind::EscapeSequence
            | ElixirNodeKind::SigilName
            | ElixirNodeKind::SigilModifiers
            | ElixirNodeKind::OperatorIdentifier => {}
            ElixirNodeKind::Source
            | ElixirNodeKind::AccessCall
            | ElixirNodeKind::AfterBlock
            | ElixirNodeKind::Arguments
            | ElixirNodeKind::BinaryOperator
            | ElixirNodeKind::Bitstring
            | ElixirNodeKind::Block
            | ElixirNodeKind::Body
            | ElixirNodeKind::CatchBlock
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::DoBlock
            | ElixirNodeKind::ElseBlock
            | ElixirNodeKind::Interpolation
            | ElixirNodeKind::Keywords
            | ElixirNodeKind::List
            | ElixirNodeKind::Map
            | ElixirNodeKind::MapContent
            | ElixirNodeKind::Pair
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::RescueBlock
            | ElixirNodeKind::Sigil
            | ElixirNodeKind::StabClause
            | ElixirNodeKind::String
            | ElixirNodeKind::Struct
            | ElixirNodeKind::Tuple
            | ElixirNodeKind::UnaryOperator => {
                self.push_children(node, SiblingDispatch::Visit);
            }
        }
    }

    /// Handle `=` match expressions: evaluate RHS first, then declare LHS pattern bindings.
    fn step_binary_operator(&mut self, node: ExNode) -> Flag {
        if schemas::node_op(self.operators, node) != ElixirOperator::Match {
            return Flag::Lowered;
        }
        if let NodeSlot::Present(left) =
            schemas::child_by_field(self.nodes, node, ElixirField::Left)
        {
            self.work.push(ExWorkStep::Pattern {
                node: left,
                anchor_mode: ExPatternAnchor::Enclosing(node),
                category: ExBindingCategory::Variable,
            });
        }
        if let NodeSlot::Present(right) =
            schemas::child_by_field(self.nodes, node, ElixirField::Right)
        {
            self.work.push(ExWorkStep::Visit(right));
        }
        Flag::Raised
    }

    /// Enqueue an Elixir `Call` expression, delegating special forms to `bindings_forms`.
    fn step_call(&mut self, node: ExNode) {
        let NodeSlot::Present(target) =
            schemas::child_by_field(self.nodes, node, ElixirField::Target)
        else {
            self.push_children(node, SiblingDispatch::Visit);
            return;
        };
        let Some(&tflat) = self.nodes.get(schemas::u32_to_usize(target.0)) else {
            self.push_children(node, SiblingDispatch::Visit);
            return;
        };
        if tflat.kind() != ElixirNodeKind::Identifier {
            self.push_children(node, SiblingDispatch::Visit);
            return;
        }
        let callee = schemas::flat_text(tflat, self.source);
        match callee {
            KW_DEFMODULE | KW_DEFPROTOCOL | KW_DEFIMPL => self.visit_module_def(node),
            KW_DEF | KW_DEFP | KW_DEFMACRO | KW_DEFMACROP | KW_DEFGUARD | KW_DEFGUARDP => {
                self.visit_function_def(node);
            }
            KW_ALIAS | KW_IMPORT | KW_REQUIRE | KW_USE => self.visit_directive_call(node),
            KW_CASE | KW_RECEIVE | KW_TRY => self.visit_clause_form(node, ClauseFormKind::Pattern),
            KW_COND => self.visit_clause_form(node, ClauseFormKind::Cond),
            KW_IF | KW_UNLESS => self.visit_branch_form(node),
            KW_WITH | KW_FOR => self.visit_generator_form(node),
            _ => self.push_children(node, SiblingDispatch::Visit),
        }
    }
}
