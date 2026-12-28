//! Lazy per-file Bash scope and variable/function binding pass producing pure `ScopeAction`s.

use super::super::constants::BASH_BUILTIN_VARIABLES;
use super::super::schemas;
use super::super::types::{
    BashNode, BindingCategory, FlatBashNode, OpToken, OperatorLookup, OptionalIdx, ScopeAction,
    SourceText,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclPlacement, NamespaceId,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Lexical namespace for Bash variables.
pub(in super::super) const NAMESPACE_VAR: NamespaceId = NamespaceId(0);
/// Lexical namespace for Bash shell functions.
pub(in super::super) const NAMESPACE_FUNC: NamespaceId = NamespaceId(1);

/// Pure-data flat-AST Bash walker collecting ordered `ScopeAction`s for `LexicalScopeServicePort`.
struct Builder<'ast> {
    /// Flat preorder Bash AST nodes.
    nodes: &'ast [FlatBashNode],
    /// Source text.
    source: SourceText<'ast>,
    /// Source byte length for root span clamping.
    source_len: Offset,
    /// Built-in Bash shell variable names.
    builtins: FxHashSet<&'static str>,
    /// Hoisted shell function names in this script.
    known_funcs: FxHashSet<&'ast str>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
    /// Active lexical scope nesting depth (`0` at script root).
    scope_depth: usize,
    /// Whether the walker is currently inside an arithmetic context (`$(( ))`, `(( ))`, subscript).
    in_arithmetic: Flag,
    /// Ordered pure-data scope and binding actions.
    actions: Vec<ScopeAction<'ast>>,
}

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
        builtins: BASH_BUILTIN_VARIABLES.iter().copied().collect(),
        known_funcs: FxHashSet::with_hasher(FxBuildHasher),
        scope_spans,
        synth_scope: 0_u32,
        scope_depth: 0_usize,
        in_arithmetic: Flag::Lowered,
        actions: Vec::new(),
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
        let parent = BashNode(flat.parent);
        ancestors.push(parent);
        if parent.0 == 0_u32 {
            break;
        }
        curr = parent;
    }
    reverse_tail(ancestors, start_len);
}

/// Reverse newly pushed items starting at `base` so LIFO popping visits them in source order.
fn reverse_tail<T>(items: &mut [T], base: usize) {
    if let Some(tail) = items.get_mut(base..) {
        tail.reverse();
    }
}

/// Whether `node` has a direct child sharing its exact byte span.
fn has_same_span_child(nodes: &[FlatBashNode], node: BashNode, flat: FlatBashNode) -> Flag {
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return Flag::Lowered;
    };
    while child < flat.subtree_end {
        let cflat = schemas::require_node(nodes, BashNode(child));
        if cflat.start == flat.start && cflat.end == flat.end {
            return Flag::Raised;
        }
        child = cflat.subtree_end;
    }
    Flag::Lowered
}

impl<'ast> Builder<'ast> {
    /// Classify whether `name` is a standard Bash built-in shell variable.
    fn builtin_status(&self, name: &str) -> BuiltinStatus {
        if self.builtins.contains(name) {
            BuiltinStatus::Builtin
        } else {
            BuiltinStatus::User
        }
    }

    /// Push a lexical scope for `node`.
    fn push_scope(&mut self, node: BashNode) {
        let flat = schemas::require_node(self.nodes, node);
        let raw_span = schemas::flat_span(flat, self.source_len);
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = self.synth_scope.saturating_add(1_u32);
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope)),
                end: Offset::from(u32::MAX),
            }
        };
        self.scope_depth = self.scope_depth.saturating_add(1_usize);
        self.actions.push(ScopeAction::PushScope(scope_span));
    }

    /// Pop the active lexical scope frame.
    fn pop_scope(&mut self) {
        self.scope_depth = self.scope_depth.saturating_sub(1_usize);
        self.actions.push(ScopeAction::PopScope);
    }

    /// Record `node`'s owning scope when no same-span child or existing scope owns that span.
    fn record_scope(&mut self, node: BashNode, flat: FlatBashNode, span: ByteSpan) {
        if has_same_span_child(self.nodes, node, flat) == Flag::Lowered
            && !self.scope_spans.contains(&span)
        {
            self.actions.push(ScopeAction::RecordNodeScope(span));
        }
    }

    /// Declare or update a variable binding and record its declaration occurrence.
    fn declare_var(
        &mut self,
        name: &'ast str,
        decl_span: ByteSpan,
        anchor: BashNode,
        category: BindingCategory,
        placement: DeclPlacement,
    ) {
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

    /// Declare a function symbol in the script root scope.
    fn declare_func(&mut self, name: &'ast str, decl_span: ByteSpan, anchor: BashNode) {
        let node_span =
            schemas::flat_span(schemas::require_node(self.nodes, anchor), self.source_len);
        self.known_funcs.extend([name]);
        self.actions.push(ScopeAction::RecordNodeScope(decl_span));
        self.actions.push(ScopeAction::Declare {
            namespace: NAMESPACE_FUNC,
            name,
            category: BindingCategory::Function,
            decl_span,
            node_span,
            placement: DeclPlacement::CurrentScope,
            anchor,
        });
    }

    /// Record a variable reference occurrence at `node`.
    fn record_var_ref(&mut self, node: BashNode, access: BindingAccess) {
        let flat = schemas::require_node(self.nodes, node);
        let span = schemas::flat_span(flat, self.source_len);
        let name = schemas::flat_text(flat, self.source);
        self.actions.push(ScopeAction::RecordNodeScope(span));
        self.actions.push(ScopeAction::RecordRef {
            namespace: NAMESPACE_VAR,
            name,
            span,
            access,
            builtin: self.builtin_status(name),
        });
    }

    /// Push direct AST children of `node` as `VisitStep::Visit` items in reverse grammar order.
    fn push_visit_children(&self, node: BashNode, stack: &mut Vec<VisitStep>) {
        let flat = schemas::require_node(self.nodes, node);
        let base = stack.len();
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        while child < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(child));
            stack.push(VisitStep::Visit(BashNode(child)));
            child = cflat.subtree_end;
        }
        reverse_tail(stack, base);
    }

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
                let name_flat = schemas::require_node(self.nodes, BashNode(name_idx));
                let name = schemas::flat_text(name_flat, self.source);
                if !name.is_empty() {
                    let span = schemas::flat_span(name_flat, self.source_len);
                    self.declare_func(name, span, fn_node);
                }
            }
        }
    }

    /// Visit one AST node and enqueue its children or semantic binding actions.
    fn visit_node(&mut self, node: BashNode, stack: &mut Vec<VisitStep>) {
        let flat = schemas::require_node(self.nodes, node);
        if flat.kind == Node::FunctionDefinition {
            self.push_scope(node);
            stack.push(VisitStep::PopScope);
            if let OptionalIdx::At(body) =
                schemas::first_child_by_field(self.nodes, node, Field::Body)
            {
                stack.push(VisitStep::Visit(BashNode(body)));
            }
            return;
        }
        let span = schemas::flat_span(flat, self.source_len);
        self.record_scope(node, flat, span);

        if flat.kind == Node::DeclarationCommand {
            self.enqueue_declaration(node, flat, stack);
        } else if flat.kind == Node::VariableAssignment {
            self.enqueue_assignment(
                node,
                BindingCategory::Variable,
                DeclPlacement::RootOrEnclosing,
                stack,
            );
        } else if flat.kind == Node::ForStatement {
            self.enqueue_for(node, flat, stack);
        } else if flat.kind == Node::SimpleExpansion {
            self.step_simple_expansion(node, stack);
        } else if flat.kind == Node::Expansion {
            self.enqueue_expansion(node, flat, stack);
        } else if matches!(
            flat.kind,
            Node::ArithmeticExpansion | Node::CStyleForStatement
        ) || (matches!(flat.kind, Node::CompoundStatement | Node::TestCommand)
            && matches!(
                flat.op,
                OpToken::Tok {
                    kind: Token::DoubleLParen,
                    ..
                }
            ))
        {
            stack.push(VisitStep::EnterArith(node));
        } else if flat.kind == Node::Command {
            self.step_command(node, stack);
        } else if flat.kind == Node::VariableName {
            if self.in_arithmetic == Flag::Raised {
                let name = schemas::flat_text(flat, self.source);
                self.actions.push(ScopeAction::ArithReadIfUndeclared {
                    name,
                    span,
                    builtin: self.builtin_status(name),
                });
            }
        } else {
            self.push_visit_children(node, stack);
        }
    }

    /// Iteratively visit all AST descendants of `root` in Bash execution/lexical order.
    fn run_visit(&mut self, root: BashNode) {
        let mut stack = Vec::with_capacity(64_usize);
        self.push_visit_children(root, &mut stack);
        while let Some(step) = stack.pop() {
            match step {
                VisitStep::Visit(node) => self.visit_node(node, &mut stack),
                VisitStep::PopScope => self.pop_scope(),
                VisitStep::RestoreArith(saved) => self.in_arithmetic = saved,
                VisitStep::EnterArith(node) => {
                    let saved = self.in_arithmetic;
                    self.in_arithmetic = Flag::Raised;
                    stack.push(VisitStep::RestoreArith(saved));
                    stack.push(VisitStep::ArithVisit(node));
                }
                VisitStep::ArithVisit(node) => self.step_arith_visit(node, &mut stack),
                VisitStep::ArithAssignVar { lhs, node, access } => {
                    self.record_arith_assign(lhs, node, access);
                }
                VisitStep::Assignment {
                    node,
                    category,
                    placement,
                } => self.enqueue_assignment(node, category, placement, &mut stack),
                VisitStep::DeclareVar {
                    target_var,
                    anchor,
                    category,
                    placement,
                } => {
                    let tflat = schemas::require_node(self.nodes, target_var);
                    let name = schemas::flat_text(tflat, self.source);
                    if !name.is_empty() {
                        let span = schemas::flat_span(tflat, self.source_len);
                        self.declare_var(name, span, anchor, category, placement);
                    }
                }
                VisitStep::DeclVarName {
                    var_node,
                    decl_node,
                    category,
                    placement,
                } => self.record_decl_var_name(var_node, decl_node, category, placement),
                VisitStep::RecordVarRead(node) => self.record_var_ref(node, BindingAccess::Read),
            }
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
        let name = schemas::flat_text(vflat, self.source);
        if name.is_empty() {
            return;
        }
        let span = schemas::flat_span(vflat, self.source_len);
        if category == BindingCategory::Export {
            let node_span = schemas::flat_span(
                schemas::require_node(self.nodes, decl_node),
                self.source_len,
            );
            self.actions.push(ScopeAction::RefOrDeclare {
                name,
                decl_span: span,
                node_span,
                ref_access: BindingAccess::Read,
                category,
                placement,
                builtin: self.builtin_status(name),
                anchor: decl_node,
            });
        } else {
            self.declare_var(name, span, decl_node, category, placement);
        }
    }

    /// Enqueue children of a `declaration_command` (`local`, `export`, `declare`, `readonly`, `typeset`).
    fn enqueue_declaration(&self, node: BashNode, flat: FlatBashNode, stack: &mut Vec<VisitStep>) {
        let keyword = match schemas::operator_lookup(flat) {
            OperatorLookup::Found { start, end, .. } => schemas::span_text(start, end, self.source),
            OperatorLookup::Absent => "",
        };
        let mut flags = DeclFlags::new();
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        while child < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(child));
            if cflat.kind == Node::Word {
                let word = schemas::flat_text(cflat, self.source);
                if word.starts_with('-') {
                    flags.scan_word(word);
                }
            }
            child = cflat.subtree_end;
        }
        let in_func = self.scope_depth > 0_usize;
        let (category, placement) = if keyword == "export" || flags.export == Flag::Raised {
            (BindingCategory::Export, DeclPlacement::RootOrEnclosing)
        } else if keyword == "readonly" || flags.readonly == Flag::Raised {
            let place = if in_func && flags.global == Flag::Lowered && keyword != "readonly" {
                DeclPlacement::CurrentScope
            } else {
                DeclPlacement::RootOrEnclosing
            };
            (BindingCategory::Readonly, place)
        } else if keyword == "local"
            || (matches!(keyword, "declare" | "typeset")
                && in_func
                && flags.global == Flag::Lowered)
        {
            (BindingCategory::Local, DeclPlacement::CurrentScope)
        } else {
            (BindingCategory::Variable, DeclPlacement::RootOrEnclosing)
        };

        let base = stack.len();
        let Some(mut arg_child) = node.0.checked_add(1_u32) else {
            return;
        };
        while arg_child < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(arg_child));
            let cnode = BashNode(arg_child);
            if cflat.kind == Node::VariableAssignment {
                stack.push(VisitStep::Assignment {
                    node: cnode,
                    category,
                    placement,
                });
            } else if cflat.kind == Node::VariableName {
                stack.push(VisitStep::DeclVarName {
                    var_node: cnode,
                    decl_node: node,
                    category,
                    placement,
                });
            } else {
                stack.push(VisitStep::Visit(cnode));
            }
            arg_child = cflat.subtree_end;
        }
        reverse_tail(stack, base);
    }

    /// Enqueue a `variable_assignment` (`name=value` or `arr[idx]=value`).
    fn enqueue_assignment(
        &self,
        node: BashNode,
        category: BindingCategory,
        placement: DeclPlacement,
        stack: &mut Vec<VisitStep>,
    ) {
        let base = stack.len();
        if let OptionalIdx::At(val) = schemas::first_child_by_field(self.nodes, node, Field::Value)
        {
            stack.push(VisitStep::Visit(BashNode(val)));
        }
        if let OptionalIdx::At(lhs_idx) =
            schemas::first_child_by_field(self.nodes, node, Field::Name)
        {
            let lhs = BashNode(lhs_idx);
            let lhs_flat = schemas::require_node(self.nodes, lhs);
            let target_var = if lhs_flat.kind == Node::Subscript {
                if let OptionalIdx::At(idx_node) =
                    schemas::first_child_by_field(self.nodes, lhs, Field::Index)
                {
                    stack.push(VisitStep::EnterArith(BashNode(idx_node)));
                }
                schemas::first_child_by_field(self.nodes, lhs, Field::Name)
            } else {
                OptionalIdx::At(lhs_idx)
            };
            if let OptionalIdx::At(var_idx) = target_var {
                stack.push(VisitStep::DeclareVar {
                    target_var: BashNode(var_idx),
                    anchor: node,
                    category,
                    placement,
                });
            }
        }
        reverse_tail(stack, base);
    }

    /// Enqueue a `for var in words; do ... done` statement.
    fn enqueue_for(&self, node: BashNode, flat: FlatBashNode, stack: &mut Vec<VisitStep>) {
        let base = stack.len();
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        while child < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(child));
            if cflat.field == Field::Value {
                stack.push(VisitStep::Visit(BashNode(child)));
            }
            child = cflat.subtree_end;
        }
        if let OptionalIdx::At(var_idx) =
            schemas::first_child_by_field(self.nodes, node, Field::Variable)
        {
            stack.push(VisitStep::DeclareVar {
                target_var: BashNode(var_idx),
                anchor: node,
                category: BindingCategory::Variable,
                placement: DeclPlacement::RootOrEnclosing,
            });
        }
        if let OptionalIdx::At(body_idx) =
            schemas::first_child_by_field(self.nodes, node, Field::Body)
        {
            stack.push(VisitStep::Visit(BashNode(body_idx)));
        }
        reverse_tail(stack, base);
    }

    /// Handle a `$var` `simple_expansion`.
    fn step_simple_expansion(&mut self, node: BashNode, stack: &mut Vec<VisitStep>) {
        let OptionalIdx::At(inner_idx) = schemas::first_child(self.nodes, node) else {
            return;
        };
        let inner = BashNode(inner_idx);
        let iflat = schemas::require_node(self.nodes, inner);
        if iflat.kind == Node::VariableName {
            stack.push(VisitStep::RecordVarRead(inner));
        } else if iflat.kind == Node::SpecialVariableName {
            let span = schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len);
            self.actions.push(ScopeAction::RecordRef {
                namespace: NAMESPACE_VAR,
                name: schemas::flat_text(iflat, self.source),
                span,
                access: BindingAccess::Read,
                builtin: BuiltinStatus::Builtin,
            });
        } else {
            self.push_visit_children(node, stack);
        }
    }

    /// Enqueue a `${...}` `expansion`.
    fn enqueue_expansion(&self, node: BashNode, flat: FlatBashNode, stack: &mut Vec<VisitStep>) {
        let is_default_assign = match schemas::operator_lookup(flat) {
            OperatorLookup::Found { start, end, .. }
                if matches!(schemas::span_text(start, end, self.source), ":=" | "=") =>
            {
                Flag::Raised
            }
            OperatorLookup::Found { .. } | OperatorLookup::Absent => Flag::Lowered,
        };
        let base = stack.len();
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        let mut saw_target = Flag::Lowered;
        while child < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(child));
            let cnode = BashNode(child);
            if saw_target == Flag::Lowered && cflat.kind == Node::VariableName {
                saw_target = Flag::Raised;
                if is_default_assign == Flag::Raised {
                    stack.push(VisitStep::DeclareVar {
                        target_var: cnode,
                        anchor: node,
                        category: BindingCategory::Variable,
                        placement: DeclPlacement::RootOrEnclosing,
                    });
                } else {
                    stack.push(VisitStep::RecordVarRead(cnode));
                }
            } else if saw_target == Flag::Lowered && cflat.kind == Node::Subscript {
                saw_target = Flag::Raised;
                if let OptionalIdx::At(arr_var) =
                    schemas::first_child_by_field(self.nodes, cnode, Field::Name)
                {
                    stack.push(VisitStep::RecordVarRead(BashNode(arr_var)));
                }
                if let OptionalIdx::At(idx_node) =
                    schemas::first_child_by_field(self.nodes, cnode, Field::Index)
                {
                    stack.push(VisitStep::EnterArith(BashNode(idx_node)));
                }
            } else {
                stack.push(VisitStep::Visit(cnode));
            }
            child = cflat.subtree_end;
        }
        reverse_tail(stack, base);
    }

    /// Record an arithmetic assignment target variable after its RHS has been visited.
    fn record_arith_assign(&mut self, lhs: BashNode, node: BashNode, access: BindingAccess) {
        let lflat = schemas::require_node(self.nodes, lhs);
        let name = schemas::flat_text(lflat, self.source);
        let span = schemas::flat_span(lflat, self.source_len);
        let node_span =
            schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len);
        self.actions.push(ScopeAction::RefOrDeclare {
            name,
            decl_span: span,
            node_span,
            ref_access: access,
            category: BindingCategory::Variable,
            placement: DeclPlacement::RootOrEnclosing,
            builtin: self.builtin_status(name),
            anchor: node,
        });
    }

    /// Process one arithmetic expression node, pushing RHS before LHS assignments.
    fn step_arith_visit(&self, node: BashNode, stack: &mut Vec<VisitStep>) {
        let flat = schemas::require_node(self.nodes, node);
        if flat.kind == Node::BinaryExpression
            && let OperatorLookup::Found { start, end, .. } = schemas::operator_lookup(flat)
            && let op_text = schemas::span_text(start, end, self.source)
            && matches!(
                op_text,
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "&=" | "|=" | "^=" | "**="
            )
        {
            if let OptionalIdx::At(lhs_idx) =
                schemas::first_child_by_field(self.nodes, node, Field::Left)
            {
                let lhs = BashNode(lhs_idx);
                let lflat = schemas::require_node(self.nodes, lhs);
                if lflat.kind == Node::VariableName {
                    let access = if op_text == "=" {
                        BindingAccess::Write
                    } else {
                        BindingAccess::ReadWrite
                    };
                    stack.push(VisitStep::ArithAssignVar { lhs, node, access });
                } else {
                    stack.push(VisitStep::ArithVisit(lhs));
                }
            }
            if let OptionalIdx::At(rhs_idx) =
                schemas::first_child_by_field(self.nodes, node, Field::Right)
            {
                stack.push(VisitStep::ArithVisit(BashNode(rhs_idx)));
            }
        } else {
            self.push_visit_children(node, stack);
        }
    }

    /// Handle a simple `command`, resolving calls to declared shell functions.
    fn step_command(&mut self, node: BashNode, stack: &mut Vec<VisitStep>) {
        if let OptionalIdx::At(cmd_name_idx) =
            schemas::first_child_by_field(self.nodes, node, Field::Name)
            && let OptionalIdx::At(word_idx) =
                schemas::single_child(self.nodes, BashNode(cmd_name_idx))
        {
            let wflat = schemas::require_node(self.nodes, BashNode(word_idx));
            if wflat.kind == Node::Word {
                let name = schemas::flat_text(wflat, self.source);
                if self.known_funcs.contains(name) {
                    let span = schemas::flat_span(wflat, self.source_len);
                    self.actions.push(ScopeAction::RecordRef {
                        namespace: NAMESPACE_FUNC,
                        name,
                        span,
                        access: BindingAccess::Read,
                        builtin: BuiltinStatus::User,
                    });
                }
            }
        }
        self.push_visit_children(node, stack);
    }
}

/// Flags scanned from `-g` / `-x` / `-r` options on a Bash declaration command.
struct DeclFlags {
    /// `-g` global scope flag.
    global: Flag,
    /// `-x` export flag.
    export: Flag,
    /// `-r` readonly flag.
    readonly: Flag,
}

impl DeclFlags {
    /// Initialize all declaration flags lowered.
    const fn new() -> Self {
        Self {
            global: Flag::Lowered,
            export: Flag::Lowered,
            readonly: Flag::Lowered,
        }
    }

    /// Scan one option word (e.g. `-gx`) in a single byte pass to populate `self`.
    fn scan_word(&mut self, word: &str) {
        for &byte in word.as_bytes() {
            match byte {
                b'g' => self.global = Flag::Raised,
                b'x' => self.export = Flag::Raised,
                b'r' => self.readonly = Flag::Raised,
                _ => {}
            }
        }
    }
}

/// One pending work item for iterative Bash lexical-scope traversal.
enum VisitStep {
    /// Visit an AST node in Bash execution/lexical order.
    Visit(BashNode),
    /// Pop the active lexical scope frame after a function body finishes.
    PopScope,
    /// Restore `in_arithmetic` flag after leaving an arithmetic context.
    RestoreArith(Flag),
    /// Enter an arithmetic context rooted at `node`.
    EnterArith(BashNode),
    /// Visit an arithmetic expression node.
    ArithVisit(BashNode),
    /// Record an arithmetic assignment target variable after its RHS has been visited.
    ArithAssignVar {
        /// LHS `variable_name` node.
        lhs: BashNode,
        /// Enclosing assignment `binary_expression` node.
        node: BashNode,
        /// Write or read-write access kind.
        access: BindingAccess,
    },
    /// Visit a `variable_assignment` (`name=value` or `arr[idx]=value`).
    Assignment {
        /// Enclosing `variable_assignment` node.
        node: BashNode,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Declare a variable binding at `target_var` anchored to `anchor`.
    DeclareVar {
        /// Bound `variable_name` node.
        target_var: BashNode,
        /// Enclosing declaration anchor node.
        anchor: BashNode,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Record a bare `variable_name` argument of a `declaration_command`.
    DeclVarName {
        /// Bare `variable_name` child node.
        var_node: BashNode,
        /// Enclosing `declaration_command` node.
        decl_node: BashNode,
        /// Variable binding category.
        category: BindingCategory,
        /// Scope placement for the variable.
        placement: DeclPlacement,
    },
    /// Record a variable read occurrence at `node`.
    RecordVarRead(BashNode),
}
