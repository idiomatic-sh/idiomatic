//! Lazy per-file Bash scope and variable/function binding pass producing pure `ScopeAction`s.

use super::super::constants::{BASH_BUILTIN_VARIABLES, EMPTY_TEXT, OP_COLON_EQ_STR, OP_EQ_STR};
use super::super::schemas;
use super::super::types::{
    BashNode, BashTextSlice, BindingCategory, FlatBashNode, ItemCount, OpToken, OperatorLookup,
    OptionalIdx, ScopeAction, ScopeDepth, SliceIdx, SourceText, SymbolName,
};
use super::bindings_steps::{
    Builder, DeclFlags, NAMESPACE_FUNC, NAMESPACE_VAR, QueueExpansionArgs, QueueForArgs,
    ScanDeclFlagsArgs, VisitStep,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::schema::{BuiltinStatus, DeclPlacement};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Collect ordered Bash lexical scope and binding actions for `nodes`.
pub(in super::super) fn collect_binding_actions<'ast>(
    nodes: &'ast [FlatBashNode],
    source: SourceText<'ast>,
    source_len: Offset,
) -> Vec<ScopeAction<'ast>> {
    let root = BashNode(0_u32);
    let root_flat = schemas::require_node(nodes, root);
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([schemas::flat_span(root_flat, source_len)]);
    let mut builder = Builder {
        nodes,
        source,
        source_len,
        builtins: BASH_BUILTIN_VARIABLES
            .iter()
            .copied()
            .map(SymbolName)
            .collect(),
        known_funcs: FxHashSet::with_hasher(FxBuildHasher),
        scope_spans,
        synth_scope: ItemCount(0_u32),
        scope_depth: ScopeDepth(0_usize),
        in_arithmetic: Flag::Lowered,
        actions: Vec::new(),
        stack: Vec::with_capacity(64_usize),
    };
    builder.hoist_functions();
    builder.run_visit(root);
    builder.actions
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors(
    nodes: &[FlatBashNode],
    target: BashNode,
    ancestors: &mut Vec<BashNode>,
) {
    if target.0 == 0_u32 {
        return;
    }
    let start_len = ancestors.len();
    let mut curr = target;
    while curr.0 > 0_u32 {
        let flat = schemas::require_node(nodes, curr);
        let parent = BashNode(flat.parent.0);
        ancestors.push(parent);
        if parent.0 == 0_u32 {
            break;
        }
        curr = parent;
    }
    if let Some(tail) = ancestors.get_mut(start_len..) {
        tail.reverse();
    }
}

impl Builder<'_> {
    /// Hoist all top-level and nested function definitions in linear preorder so forward calls resolve.
    fn hoist_functions(&mut self) {
        for (raw_idx, &flat) in self.nodes.iter().enumerate() {
            if flat.kind != Node::FunctionDefinition {
                continue;
            }
            let Ok(idx) = u32::try_from(raw_idx) else {
                break;
            };
            let fn_node = BashNode(idx);
            if let OptionalIdx::At(name_idx) =
                schemas::first_child_by_field(self.nodes, fn_node, Field::Name)
            {
                let name_flat = schemas::require_node(self.nodes, BashNode(name_idx.0));
                let name = SymbolName(schemas::flat_text(name_flat, self.source).0);
                if !name.0.is_empty() {
                    let decl_span = schemas::flat_span(name_flat, self.source_len);
                    let node_span = schemas::flat_span(flat, self.source_len);
                    self.known_funcs.extend([name]);
                    self.actions.push(ScopeAction::RecordNodeScope(decl_span));
                    self.actions.push(ScopeAction::Declare {
                        namespace: NAMESPACE_FUNC,
                        name,
                        category: BindingCategory::Function,
                        decl_span,
                        node_span,
                        placement: DeclPlacement::CurrentScope,
                        anchor: fn_node,
                    });
                }
            }
        }
    }

    /// Iteratively visit all AST descendants of `root` in a single flat worklist loop.
    pub(super) fn run_visit(&mut self, root: BashNode) {
        self.queue_children(root);
        while let Some(step) = self.stack.pop() {
            match step {
                VisitStep::PushChildren {
                    child,
                    subtree_end,
                    base,
                } => {
                    if child.0 < subtree_end.0 {
                        let cflat = schemas::require_node(self.nodes, child);
                        self.stack.push(VisitStep::Visit(child));
                        self.stack.push(VisitStep::PushChildren {
                            child: BashNode(cflat.subtree_end.0),
                            subtree_end,
                            base,
                        });
                    } else {
                        self.reverse_stack_from(base);
                    }
                }
                VisitStep::ScanDeclFlags(args) => self.step_scan_decl_flags(args),
                VisitStep::QueueDeclArgs(args) => self.step_queue_decl_args(args),
                VisitStep::QueueFor(args) => self.step_queue_for(args),
                VisitStep::QueueExpansion(args) => self.step_queue_expansion(args),
                VisitStep::Visit(node) => self.visit_node_step(node),
                VisitStep::PopScope => {
                    self.scope_depth.0 = self.scope_depth.0.saturating_sub(1_usize);
                    self.actions.push(ScopeAction::PopScope);
                }
                VisitStep::RestoreArith(saved) => self.in_arithmetic = saved,
                VisitStep::EnterArith(node) => {
                    let saved = self.in_arithmetic;
                    self.in_arithmetic = Flag::Raised;
                    self.stack.push(VisitStep::RestoreArith(saved));
                    self.stack.push(VisitStep::ArithVisit(node));
                }
                VisitStep::ArithVisit(node) => self.step_arith_visit(node),
                VisitStep::ArithAssignVar { lhs, node, access } => {
                    self.record_arith_assign(lhs, node, access);
                }
                VisitStep::Assignment {
                    node,
                    category,
                    placement,
                } => self.enqueue_assignment(node, category, placement),
                VisitStep::DeclareVar {
                    target_var,
                    anchor,
                    category,
                    placement,
                } => self.record_declare_var(target_var, anchor, category, placement),
                VisitStep::DeclVarName {
                    var_node,
                    decl_node,
                    category,
                    placement,
                } => self.record_decl_var_name(var_node, decl_node, category, placement),
                VisitStep::RecordVarRead(node) => {
                    let flat = schemas::require_node(self.nodes, node);
                    let span = schemas::flat_span(flat, self.source_len);
                    let name = SymbolName(schemas::flat_text(flat, self.source).0);
                    self.actions.push(ScopeAction::RecordNodeScope(span));
                    self.actions.push(ScopeAction::RecordRef {
                        namespace: NAMESPACE_VAR,
                        name,
                        span,
                        access: BindingAccess::Read,
                        builtin: self.builtin_status(name),
                    });
                }
            }
        }
    }

    /// Visit one AST node without inner loops, enqueuing flat continuation steps.
    pub(super) fn visit_node_step(&mut self, node: BashNode) {
        let flat = schemas::require_node(self.nodes, node);
        if flat.kind == Node::FunctionDefinition {
            let raw_span = schemas::flat_span(flat, self.source_len);
            let scope_span = if self.scope_spans.insert(raw_span) {
                raw_span
            } else {
                self.synth_scope.0 = self.synth_scope.0.saturating_add(1_u32);
                ByteSpan {
                    start: Offset::from(u32::MAX.saturating_sub(self.synth_scope.0)),
                    end: Offset::from(u32::MAX),
                }
            };
            self.scope_depth.0 = self.scope_depth.0.saturating_add(1_usize);
            self.actions.push(ScopeAction::PushScope(scope_span));
            self.stack.push(VisitStep::PopScope);
            if let OptionalIdx::At(body) =
                schemas::first_child_by_field(self.nodes, node, Field::Body)
            {
                self.stack.push(VisitStep::Visit(BashNode(body.0)));
            }
            return;
        }
        let span = schemas::flat_span(flat, self.source_len);
        let scope_spans: &FxHashSet<_> = &self.scope_spans;
        if schemas::has_same_span_child(self.nodes, node, flat) == Flag::Lowered
            && !scope_spans.contains(&span)
        {
            self.actions.push(ScopeAction::RecordNodeScope(span));
        }

        match flat.kind {
            Node::DeclarationCommand => {
                let keyword = match schemas::operator_lookup(flat) {
                    OperatorLookup::Found { start, end, .. } => {
                        schemas::span_text(start, end, self.source)
                    }
                    OperatorLookup::Absent => BashTextSlice(EMPTY_TEXT),
                };
                if let Some(first) = node.0.checked_add(1_u32) {
                    self.stack.push(VisitStep::ScanDeclFlags(ScanDeclFlagsArgs {
                        node,
                        child: BashNode(first),
                        subtree_end: flat.subtree_end,
                        keyword: SymbolName(keyword.0),
                        flags: DeclFlags::new(),
                    }));
                }
            }
            Node::VariableAssignment => {
                self.enqueue_assignment(
                    node,
                    BindingCategory::Variable,
                    DeclPlacement::RootOrEnclosing,
                );
            }
            Node::ForStatement => {
                if let Some(first) = node.0.checked_add(1_u32) {
                    self.stack.push(VisitStep::QueueFor(QueueForArgs {
                        for_node: node,
                        child: BashNode(first),
                        subtree_end: flat.subtree_end,
                        base: SliceIdx(self.stack.len()),
                    }));
                }
            }
            Node::SimpleExpansion => self.visit_simple_expansion(node, span),
            Node::Expansion => {
                let is_default_assign = match schemas::operator_lookup(flat) {
                    OperatorLookup::Found { start, end, .. } => {
                        let op = schemas::span_text(start, end, self.source).0;
                        if op == OP_COLON_EQ_STR || op == OP_EQ_STR {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        }
                    }
                    OperatorLookup::Absent => Flag::Lowered,
                };
                if let Some(first) = node.0.checked_add(1_u32) {
                    self.stack
                        .push(VisitStep::QueueExpansion(QueueExpansionArgs {
                            exp_node: node,
                            child: BashNode(first),
                            subtree_end: flat.subtree_end,
                            is_default_assign,
                            saw_target: Flag::Lowered,
                            base: SliceIdx(self.stack.len()),
                        }));
                }
            }
            Node::ArithmeticExpansion | Node::CStyleForStatement => {
                self.stack.push(VisitStep::EnterArith(node));
            }
            Node::CompoundStatement | Node::TestCommand
                if matches!(
                    flat.op,
                    OpToken::Tok {
                        kind: Token::DoubleLParen,
                        ..
                    }
                ) =>
            {
                self.stack.push(VisitStep::EnterArith(node));
            }
            Node::Command => self.visit_command(node),
            Node::VariableName => {
                if self.in_arithmetic == Flag::Raised {
                    let name = SymbolName(schemas::flat_text(flat, self.source).0);
                    self.actions.push(ScopeAction::ArithReadIfUndeclared {
                        name,
                        span,
                        builtin: self.builtin_status(name),
                    });
                }
            }
            Node::Program
            | Node::AnsiCString
            | Node::Array
            | Node::BinaryExpression
            | Node::BraceExpression
            | Node::CaseItem
            | Node::CaseStatement
            | Node::CommandName
            | Node::CommandSubstitution
            | Node::CompoundStatement
            | Node::Concatenation
            | Node::DoGroup
            | Node::ElifClause
            | Node::ElseClause
            | Node::ExtglobPattern
            | Node::FileDescriptor
            | Node::FileRedirect
            | Node::FunctionDefinition
            | Node::HeredocBody
            | Node::HeredocContent
            | Node::HeredocEnd
            | Node::HeredocRedirect
            | Node::HeredocStart
            | Node::HerestringRedirect
            | Node::IfStatement
            | Node::List
            | Node::NegatedCommand
            | Node::Number
            | Node::ParenthesizedExpression
            | Node::Pipeline
            | Node::PostfixExpression
            | Node::ProcessSubstitution
            | Node::RawString
            | Node::RedirectedStatement
            | Node::Regex
            | Node::SpecialVariableName
            | Node::String
            | Node::StringContent
            | Node::Subscript
            | Node::Subshell
            | Node::TernaryExpression
            | Node::TestCommand
            | Node::TestOperator
            | Node::TranslatedString
            | Node::UnaryExpression
            | Node::UnsetCommand
            | Node::VariableAssignments
            | Node::WhileStatement
            | Node::Word => self.queue_children(node),
        }
    }

    /// Handle a `$var` `simple_expansion` node.
    fn visit_simple_expansion(&mut self, node: BashNode, span: ByteSpan) {
        if let OptionalIdx::At(inner_idx) = schemas::first_child(self.nodes, node) {
            let inner = BashNode(inner_idx.0);
            let iflat = schemas::require_node(self.nodes, inner);
            if iflat.kind == Node::VariableName {
                self.stack.push(VisitStep::RecordVarRead(inner));
            } else if iflat.kind == Node::SpecialVariableName {
                self.actions.push(ScopeAction::RecordRef {
                    namespace: NAMESPACE_VAR,
                    name: SymbolName(schemas::flat_text(iflat, self.source).0),
                    span,
                    access: BindingAccess::Read,
                    builtin: BuiltinStatus::Builtin,
                });
            } else {
                self.queue_children(node);
            }
        }
    }

    /// Handle a `command` node, recording calls to hoisted shell functions.
    fn visit_command(&mut self, node: BashNode) {
        if let OptionalIdx::At(cmd_name_idx) =
            schemas::first_child_by_field(self.nodes, node, Field::Name)
            && let OptionalIdx::At(word_idx) =
                schemas::single_child(self.nodes, BashNode(cmd_name_idx.0))
        {
            let wflat = schemas::require_node(self.nodes, BashNode(word_idx.0));
            if wflat.kind == Node::Word {
                let name = SymbolName(schemas::flat_text(wflat, self.source).0);
                let known_funcs: &FxHashSet<_> = &self.known_funcs;
                if known_funcs.contains(&name) {
                    let wspan = schemas::flat_span(wflat, self.source_len);
                    self.actions.push(ScopeAction::RecordRef {
                        namespace: NAMESPACE_FUNC,
                        name,
                        span: wspan,
                        access: BindingAccess::Read,
                        builtin: BuiltinStatus::User,
                    });
                }
            }
        }
        self.queue_children(node);
    }

    /// Record a `DeclareVar` step into `self.actions`.
    fn record_declare_var(
        &mut self,
        target_var: BashNode,
        anchor: BashNode,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
        let tflat = schemas::require_node(self.nodes, target_var);
        let name = SymbolName(schemas::flat_text(tflat, self.source).0);
        if !name.0.is_empty() {
            let decl_span = schemas::flat_span(tflat, self.source_len);
            let node_span =
                schemas::flat_span(schemas::require_node(self.nodes, anchor), self.source_len);
            self.actions.push(ScopeAction::RecordNodeScope(decl_span));
            self.actions.push(ScopeAction::Declare {
                namespace: NAMESPACE_VAR,
                name,
                category,
                decl_span,
                node_span,
                placement,
                anchor,
            });
        }
    }

    /// Record a bare `variable_name` argument of a `declaration_command`.
    fn record_decl_var_name(
        &mut self,
        var_node: BashNode,
        decl_node: BashNode,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
        let vflat = schemas::require_node(self.nodes, var_node);
        let name = SymbolName(schemas::flat_text(vflat, self.source).0);
        if name.0.is_empty() {
            return;
        }
        let decl_span = schemas::flat_span(vflat, self.source_len);
        let node_span = schemas::flat_span(
            schemas::require_node(self.nodes, decl_node),
            self.source_len,
        );
        if category == BindingCategory::Export {
            self.actions.push(ScopeAction::RefOrDeclare {
                name,
                decl_span,
                node_span,
                ref_access: BindingAccess::Read,
                category,
                placement,
                builtin: self.builtin_status(name),
                anchor: decl_node,
            });
        } else {
            self.actions.push(ScopeAction::RecordNodeScope(decl_span));
            self.actions.push(ScopeAction::Declare {
                namespace: NAMESPACE_VAR,
                name,
                category,
                decl_span,
                node_span,
                placement,
                anchor: decl_node,
            });
        }
    }

    /// Enqueue a `variable_assignment` (`name=value` or `arr[idx]=value`).
    fn enqueue_assignment(
        &mut self,
        node: BashNode,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
        let base = SliceIdx(self.stack.len());
        if let OptionalIdx::At(val) = schemas::first_child_by_field(self.nodes, node, Field::Value)
        {
            self.stack.push(VisitStep::Visit(BashNode(val.0)));
        }
        if let OptionalIdx::At(lhs_idx) =
            schemas::first_child_by_field(self.nodes, node, Field::Name)
        {
            let lhs = BashNode(lhs_idx.0);
            let lhs_flat = schemas::require_node(self.nodes, lhs);
            let target_var = if lhs_flat.kind == Node::Subscript {
                if let OptionalIdx::At(idx_node) =
                    schemas::first_child_by_field(self.nodes, lhs, Field::Index)
                {
                    self.stack.push(VisitStep::EnterArith(BashNode(idx_node.0)));
                }
                schemas::first_child_by_field(self.nodes, lhs, Field::Name)
            } else {
                OptionalIdx::At(lhs_idx)
            };
            if let OptionalIdx::At(var_idx) = target_var {
                self.stack.push(VisitStep::DeclareVar {
                    target_var: BashNode(var_idx.0),
                    anchor: node,
                    category,
                    placement,
                });
            }
        }
        self.reverse_stack_from(base);
    }

    /// Record an arithmetic assignment target variable after its RHS has been visited.
    fn record_arith_assign(&mut self, lhs: BashNode, node: BashNode, access: BindingAccess) {
        let lflat = schemas::require_node(self.nodes, lhs);
        let name = SymbolName(schemas::flat_text(lflat, self.source).0);
        let decl_span = schemas::flat_span(lflat, self.source_len);
        let node_span =
            schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len);
        self.actions.push(ScopeAction::RefOrDeclare {
            name,
            decl_span,
            node_span,
            ref_access: access,
            category: BindingCategory::Variable,
            placement: DeclPlacement::RootOrEnclosing,
            builtin: self.builtin_status(name),
            anchor: node,
        });
    }
}
