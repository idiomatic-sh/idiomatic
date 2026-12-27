//! Lazy pure Go lexical scope and binding resolution pass directly on `&[GoFlatNode]`.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    BindingNodeAction, GoBindingKind, GoBindingsBuf, GoFlatNode, GoNode, GoOccurrence, GoSymbol,
    NodeSlot, SourceText,
};
use super::bindings_scope::{self, ActiveDeclOutcome, ActiveLookup, ActiveScopeTable, VisitAction};
use super::go_scope::{self, NodeKindLookup, ResolvedImport};
use ryo_language::Flag;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_parser_go::{GoField, GoNodeKind, GoOperator, GoTokenKind};
use std::borrow::Cow;

/// Initial worklist capacity avoiding early reallocations during iterative binding traversal.
const WORK_STACK_INIT_CAP: usize = 48_usize;

/// Pure Go lexical scope and binding walker populating reusable [`GoBindingsBuf`] in one pass.
struct BindingWalker<'ast, 'buf> {
    /// Flat preorder Go AST slice.
    nodes: &'ast [GoFlatNode],
    /// 1-to-1 preorder operator tags aligned with `nodes`.
    operators: &'ast [GoOperator],
    /// Borrowed Go source text.
    source: SourceText<'ast>,
    /// Reusable worker-local flat binding tables populated directly during traversal.
    buf: &'buf mut GoBindingsBuf,
    /// Flat O(1) active-symbol table with undo log.
    active: ActiveScopeTable<'ast>,
    /// Explicit iterative worklist stack eliminating call-stack recursion.
    work: Vec<VisitAction>,
    /// Next dense lexical scope id to allocate (`0` is reserved for file/package root scope).
    next_scope_id: u32,
}

/// Populate `buf` directly with pure Go lexical scopes and bindings over `&[GoFlatNode]`.
pub(in super::super) fn collect_bindings<'ast>(
    nodes: &'ast [GoFlatNode],
    operators: &'ast [GoOperator],
    source: SourceText<'ast>,
    buf: &mut GoBindingsBuf,
) {
    buf.scope_stack.push(0_u32);
    let mut walker = BindingWalker {
        nodes,
        operators,
        source,
        buf,
        active: ActiveScopeTable::new(),
        work: Vec::with_capacity(WORK_STACK_INIT_CAP),
        next_scope_id: 1_u32,
    };
    walker.hoist_file_declarations();
    bindings_scope::push_children(nodes, GoNode(0_u32), &mut walker.work);
    while let Some(action) = walker.work.pop() {
        match action {
            VisitAction::Visit(node) => {
                let NodeKindLookup::Known(kind) = go_scope::kind_of(walker.nodes, node) else {
                    continue;
                };
                match schemas::binding_action_of(kind) {
                    BindingNodeAction::Skip => {}
                    BindingNodeAction::Children => {
                        bindings_scope::push_children(walker.nodes, node, &mut walker.work);
                    }
                    BindingNodeAction::Ident => walker.record_use(node, BindingAccess::Read),
                    BindingNodeAction::TypeIdent => walker.record_use(node, BindingAccess::Type),
                    BindingNodeAction::Selector
                    | BindingNodeAction::Paren
                    | BindingNodeAction::QualifiedType
                    | BindingNodeAction::ShortVar
                    | BindingNodeAction::RangeOrReceive
                    | BindingNodeAction::IncDec
                    | BindingNodeAction::FieldDecl => walker.step_single_child_action(node, kind),
                    BindingNodeAction::Callable => walker.step_callable(node),
                    BindingNodeAction::BlockScope => walker.step_block_scope(node),
                    BindingNodeAction::TypeSwitch => walker.step_type_switch(node),
                    BindingNodeAction::Assign => walker.step_assignment(node),
                    BindingNodeAction::VarSpec => {
                        walker.step_local_value_spec(node, GoBindingKind::Var);
                    }
                    BindingNodeAction::ConstSpec => {
                        walker.step_local_value_spec(node, GoBindingKind::Const);
                    }
                    BindingNodeAction::TypeSpec => walker.step_local_type_spec(node),
                    BindingNodeAction::CompositeLiteral => walker.step_composite_literal(node),
                }
            }
            VisitAction::VisitChildren(node) => {
                bindings_scope::push_children(walker.nodes, node, &mut walker.work);
            }
            VisitAction::ExitScope => walker.exit_scope(),
            VisitAction::DeclareParamList { list, kind } => {
                walker.step_declare_param_list(list, kind);
            }
            VisitAction::BindShortVarAnchor(anchor) => walker.step_bind_short_var(anchor),
            VisitAction::AssignLhs { lhs, access } => walker.step_assign_lhs(lhs, access),
            VisitAction::AssignTarget { target, access } => {
                walker.step_assign_target(target, access);
            }
            VisitAction::RangeOrReceiveNode(node) => walker.step_range_or_receive(node),
            VisitAction::DeclareLocalValueSpec { node, kind } => {
                walker.step_declare_local_value_spec(node, kind);
            }
            VisitAction::VisitExprKeyLiteralBody(body) => {
                bindings_scope::push_expr_key_literal_body(walker.nodes, body, &mut walker.work);
            }
            VisitAction::VisitStructLiteralBody(body) => {
                bindings_scope::push_struct_literal_body(walker.nodes, body, &mut walker.work);
            }
        }
    }
}

impl<'ast> BindingWalker<'ast, '_> {
    /// Enter a child lexical scope for `node` and return its dense scope id.
    #[inline]
    fn enter_scope(&mut self, node: GoNode) -> u32 {
        let scope_id = self.next_scope_id;
        self.next_scope_id = self.next_scope_id.saturating_add(1_u32);
        self.buf.scope_stack.push(scope_id);
        self.buf.undo_marks.push(self.active.mark());
        match self.buf.scope_by_node.insert(node.0, scope_id) {
            Some(_) | None => {}
        }
        scope_id
    }

    /// Exit the active child lexical scope and unwind active bindings.
    #[inline]
    fn exit_scope(&mut self) {
        let popped = self.buf.scope_stack.pop();
        debug_assert!(popped.is_some(), "matching lexical scope frame");
        if let Some(mark) = self.buf.undo_marks.pop() {
            self.active.unwind_to(mark);
        }
    }

    /// Declare a borrowed or owned symbol name in the active lexical scope.
    fn declare_name(
        &mut self,
        ident: GoNode,
        anchor: GoNode,
        name: Cow<'ast, str>,
        kind: GoBindingKind,
    ) {
        if name.is_empty() || name.as_ref() == BLANK_IDENT {
            return;
        }
        let decl_span = schemas::node_span(self.nodes, ident);
        let cur_scope = match self.buf.scope_stack.last() {
            Some(&scope) => scope,
            None => 0_u32,
        };
        let Ok(next_sym) = schemas::try_node_index(self.buf.symbols.len()) else {
            return;
        };
        match self.active.bind(name, next_sym, cur_scope) {
            ActiveDeclOutcome::Redeclared(existing_sym) => {
                if let Some(sym) = self
                    .buf
                    .symbols
                    .get_mut(schemas::u32_to_usize(existing_sym))
                {
                    sym.writes = sym.writes.saturating_add(1_u32);
                    sym.has_additional = Flag::Raised;
                }
                self.buf.extra_decls.push((existing_sym, decl_span));
                match self.buf.occurrences.insert(
                    ident,
                    GoOccurrence::Symbol {
                        id: existing_sym,
                        access: BindingAccess::Declaration,
                    },
                ) {
                    Some(_) | None => {}
                }
            }
            ActiveDeclOutcome::Primary(shadowed) => {
                let clamped_depth = self
                    .buf
                    .scope_stack
                    .len()
                    .saturating_sub(1_usize)
                    .min(usize::from(u16::MAX));
                let Ok(depth) = u16::try_from(clamped_depth) else {
                    return;
                };
                self.buf.symbols.push(GoSymbol {
                    anchor,
                    primary: decl_span,
                    reads: 0_u32,
                    writes: 0_u32,
                    shadowed,
                    depth,
                    kind,
                    has_additional: Flag::Lowered,
                });
                match self.buf.occurrences.insert(
                    ident,
                    GoOccurrence::Symbol {
                        id: next_sym,
                        access: BindingAccess::Declaration,
                    },
                ) {
                    Some(_) | None => {}
                }
            }
        }
    }

    /// Record a reference occurrence (`Read`, `Write`, `ReadWrite`, or `Type`) on `node`.
    #[inline]
    fn record_use(&mut self, node: GoNode, access: BindingAccess) {
        let name = go_scope::text_of(self.nodes, node, self.source);
        if name.0.is_empty() || name.0 == BLANK_IDENT {
            return;
        }
        let occ = match self.active.lookup(name.0) {
            ActiveLookup::Found(binding) => {
                if let Some(sym) = self.buf.symbols.get_mut(schemas::u32_to_usize(binding.sym)) {
                    match access {
                        BindingAccess::Read | BindingAccess::Type => {
                            sym.reads = sym.reads.saturating_add(1_u32);
                        }
                        BindingAccess::Write => {
                            sym.writes = sym.writes.saturating_add(1_u32);
                        }
                        BindingAccess::ReadWrite => {
                            sym.reads = sym.reads.saturating_add(1_u32);
                            sym.writes = sym.writes.saturating_add(1_u32);
                        }
                        BindingAccess::Declaration => {}
                    }
                }
                GoOccurrence::Symbol {
                    id: binding.sym,
                    access,
                }
            }
            ActiveLookup::Absent => match bindings_scope::builtin_status(name) {
                BuiltinStatus::Builtin => GoOccurrence::Builtin(access),
                BuiltinStatus::User => {
                    self.buf.has_unbound = Flag::Raised;
                    GoOccurrence::Unbound(access)
                }
            },
        };
        match self.buf.occurrences.insert(node, occ) {
            Some(_) | None => {}
        }
    }

    /// Hoist top-level package declarations (Go package-block decls are mutually visible).
    fn hoist_file_declarations(&mut self) {
        let nodes = self.nodes;
        let source = self.source;
        go_scope::for_each_child(nodes, GoNode(0_u32), |child, cflat| {
            let kind = cflat.kind();
            if kind == GoNodeKind::ImportDeclaration {
                go_scope::for_each_import_spec(nodes, child, |spec| {
                    if let ResolvedImport::Bound {
                        local_name,
                        ident_node,
                        ..
                    } = go_scope::resolve_import_spec(nodes, spec, source)
                    {
                        self.declare_name(ident_node, spec, local_name, GoBindingKind::Import);
                    }
                });
            } else if kind == GoNodeKind::FunctionDeclaration {
                if let NodeSlot::Present(name) =
                    schemas::child_by_field(nodes, child, GoField::Name)
                {
                    self.declare_name(
                        name,
                        child,
                        Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                        GoBindingKind::Function,
                    );
                }
            } else if matches!(
                kind,
                GoNodeKind::VarDeclaration | GoNodeKind::ConstDeclaration
            ) {
                let bind_kind = if kind == GoNodeKind::VarDeclaration {
                    GoBindingKind::Var
                } else {
                    GoBindingKind::Const
                };
                go_scope::for_each_decl_value_spec_name(nodes, child, |name, spec| {
                    self.declare_name(
                        name,
                        spec,
                        Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                        bind_kind,
                    );
                });
            } else if kind == GoNodeKind::TypeDeclaration {
                go_scope::for_each_type_spec(nodes, child, |name, spec| {
                    self.declare_name(
                        name,
                        spec,
                        Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                        GoBindingKind::Type,
                    );
                });
            } else {
                // Other top-level nodes do not hoist package bindings.
            }
        });
    }

    /// Dispatch single-child and leaf-adjacent node actions onto the worklist.
    fn step_single_child_action(&mut self, node: GoNode, kind: GoNodeKind) {
        if kind == GoNodeKind::SelectorExpression {
            if let NodeSlot::Present(op) =
                schemas::child_by_field(self.nodes, node, GoField::Operand)
            {
                self.work.push(VisitAction::Visit(op));
            }
        } else if kind == GoNodeKind::ParenthesizedExpression
            || kind == GoNodeKind::ParenthesizedType
        {
            if let NodeSlot::Present(inner) = schemas::first_child(self.nodes, node) {
                self.work.push(VisitAction::Visit(inner));
            }
        } else if kind == GoNodeKind::QualifiedType {
            if let NodeSlot::Present(pkg) =
                schemas::child_by_field(self.nodes, node, GoField::Package)
            {
                self.record_use(pkg, BindingAccess::Read);
            }
        } else if matches!(
            kind,
            GoNodeKind::ShortVarDeclaration
                | GoNodeKind::RangeClause
                | GoNodeKind::ReceiveStatement
        ) {
            let follow = if kind == GoNodeKind::ShortVarDeclaration {
                VisitAction::BindShortVarAnchor(node)
            } else {
                VisitAction::RangeOrReceiveNode(node)
            };
            self.work.push(follow);
            if let NodeSlot::Present(rhs) =
                schemas::child_by_field(self.nodes, node, GoField::Right)
            {
                self.work.push(VisitAction::Visit(rhs));
            }
        } else if matches!(kind, GoNodeKind::IncStatement | GoNodeKind::DecStatement) {
            if let NodeSlot::Present(target) = schemas::first_child(self.nodes, node) {
                self.work.push(VisitAction::AssignTarget {
                    target,
                    access: BindingAccess::ReadWrite,
                });
            }
        } else if let NodeSlot::Present(ty) =
            schemas::child_by_field(self.nodes, node, GoField::Type)
        {
            self.work.push(VisitAction::Visit(ty));
        } else {
            // Field declaration without explicit type child.
        }
    }

    /// Enter a nested block scope and enqueue its children.
    fn step_block_scope(&mut self, node: GoNode) {
        let scope_id = self.enter_scope(node);
        debug_assert!(scope_id > 0_u32, "nested block scope id must be non-zero");
        self.work.push(VisitAction::ExitScope);
        bindings_scope::push_children(self.nodes, node, &mut self.work);
    }

    /// Declare all parameter names in `list` with category `kind`.
    fn step_declare_param_list(&mut self, list: GoNode, kind: GoBindingKind) {
        let (nodes, source) = (self.nodes, self.source);
        go_scope::for_each_param_decl_name(nodes, list, |name, param| {
            self.declare_name(
                name,
                param,
                Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                kind,
            );
        });
    }

    /// Declare all local `var_spec` or `const_spec` identifiers.
    fn step_declare_local_value_spec(&mut self, node: GoNode, kind: GoBindingKind) {
        let (nodes, source) = (self.nodes, self.source);
        go_scope::for_each_value_spec_name(nodes, node, |name| {
            self.declare_name(
                name,
                node,
                Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                kind,
            );
        });
    }

    /// Handle `lhs := rhs` for a `short_var_declaration` anchor.
    fn step_bind_short_var(&mut self, anchor: GoNode) {
        let NodeSlot::Present(lhs) = schemas::child_by_field(self.nodes, anchor, GoField::Left)
        else {
            return;
        };
        let start = self.work.len();
        let nodes = self.nodes;
        let source = self.source;
        let cur_scope = match self.buf.scope_stack.last() {
            Some(&scope) => scope,
            None => 0_u32,
        };
        go_scope::for_each_child(nodes, lhs, |item, _| {
            if go_scope::kind_of(nodes, item) != NodeKindLookup::Known(GoNodeKind::Identifier) {
                self.work.push(VisitAction::Visit(item));
                return;
            }
            let name = go_scope::text_of(nodes, item, source);
            if name.0 == BLANK_IDENT {
                return;
            }
            if let ActiveLookup::Found(binding) = self.active.lookup(name.0)
                && binding.scope == cur_scope
            {
                if let Some(sym) = self.buf.symbols.get_mut(schemas::u32_to_usize(binding.sym)) {
                    sym.writes = sym.writes.saturating_add(1_u32);
                }
                match self.buf.occurrences.insert(
                    item,
                    GoOccurrence::Symbol {
                        id: binding.sym,
                        access: BindingAccess::Write,
                    },
                ) {
                    Some(_) | None => {}
                }
            } else {
                self.declare_name(item, anchor, Cow::Borrowed(name.0), GoBindingKind::Var);
            }
        });
        if self.work.len() > start.saturating_add(1_usize)
            && let Some(pushed) = self.work.get_mut(start..)
        {
            pushed.reverse();
        }
    }

    /// Handle `range_clause` or `receive_statement` LHS (`:=` vs `=`).
    fn step_range_or_receive(&mut self, node: GoNode) {
        let NodeSlot::Present(lhs) = schemas::child_by_field(self.nodes, node, GoField::Left)
        else {
            return;
        };
        if go_scope::has_define_token(self.operators, node) == Flag::Raised {
            self.work.push(VisitAction::BindShortVarAnchor(node));
        } else {
            self.work.push(VisitAction::AssignLhs {
                lhs,
                access: BindingAccess::Write,
            });
        }
    }

    /// Process one assignment target expression, peeling parentheses via the worklist.
    fn step_assign_target(&mut self, target: GoNode, access: BindingAccess) {
        let NodeKindLookup::Known(kind) = go_scope::kind_of(self.nodes, target) else {
            return;
        };
        if kind == GoNodeKind::Identifier {
            self.record_use(target, access);
            return;
        }
        if kind == GoNodeKind::ParenthesizedExpression {
            if let NodeSlot::Present(inner) = schemas::first_child(self.nodes, target) {
                self.work.push(VisitAction::AssignTarget {
                    target: inner,
                    access,
                });
            }
            return;
        }
        self.work.push(VisitAction::Visit(target));
    }

    /// Visit every named target on an assignment LHS expression list.
    fn step_assign_lhs(&mut self, lhs: GoNode, access: BindingAccess) {
        let start = self.work.len();
        let nodes = self.nodes;
        go_scope::for_each_child(nodes, lhs, |item, _| {
            self.work.push(VisitAction::AssignTarget {
                target: item,
                access,
            });
        });
        if self.work.len() > start.saturating_add(1_usize)
            && let Some(pushed) = self.work.get_mut(start..)
        {
            pushed.reverse();
        }
    }

    /// Visit a function, method, or closure using Go's unified parameter+body lexical scope.
    fn step_callable(&mut self, node: GoNode) {
        let parts = go_scope::callable_parts(self.nodes, node);
        let scope_id = self.enter_scope(node);
        if let NodeSlot::Present(body) = parts.body {
            match self.buf.scope_by_node.insert(body.0, scope_id) {
                Some(_) | None => {}
            }
        }

        if let NodeSlot::Present(tparams) = parts.type_parameters {
            let (nodes, source) = (self.nodes, self.source);
            go_scope::for_each_type_param_name(nodes, tparams, |name, decl| {
                self.declare_name(
                    name,
                    decl,
                    Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                    GoBindingKind::Type,
                );
            });
        }

        self.work.push(VisitAction::ExitScope);
        if let NodeSlot::Present(body) = parts.body {
            self.work.push(VisitAction::VisitChildren(body));
        }
        if let NodeSlot::Present(result) = parts.result
            && go_scope::kind_of(self.nodes, result)
                == NodeKindLookup::Known(GoNodeKind::ParameterList)
        {
            self.work.push(VisitAction::DeclareParamList {
                list: result,
                kind: GoBindingKind::Result,
            });
        }
        if let NodeSlot::Present(params) = parts.parameters {
            self.work.push(VisitAction::DeclareParamList {
                list: params,
                kind: GoBindingKind::Parameter,
            });
        }
        if let NodeSlot::Present(recv) = parts.receiver {
            self.work.push(VisitAction::DeclareParamList {
                list: recv,
                kind: GoBindingKind::Receiver,
            });
        }
        if let NodeSlot::Present(result) = parts.result {
            if go_scope::kind_of(self.nodes, result)
                == NodeKindLookup::Known(GoNodeKind::ParameterList)
            {
                bindings_scope::push_param_list_types(self.nodes, result, &mut self.work);
            } else {
                self.work.push(VisitAction::Visit(result));
            }
        }
        if let NodeSlot::Present(params) = parts.parameters {
            bindings_scope::push_param_list_types(self.nodes, params, &mut self.work);
        }
        if let NodeSlot::Present(recv) = parts.receiver {
            bindings_scope::push_param_list_types(self.nodes, recv, &mut self.work);
        }
        if let NodeSlot::Present(tparams) = parts.type_parameters {
            bindings_scope::push_type_param_constraints(self.nodes, tparams, &mut self.work);
        }
    }

    /// Enqueue an assignment statement (`=` vs compound `+=`, `-=`, etc.).
    fn step_assignment(&mut self, node: GoNode) {
        let access = if matches!(
            self.operators.get(schemas::u32_to_usize(node.0)),
            Some(&GoOperator::Token(GoTokenKind::Assign))
        ) {
            BindingAccess::Write
        } else {
            BindingAccess::ReadWrite
        };
        if let NodeSlot::Present(lhs) = schemas::child_by_field(self.nodes, node, GoField::Left) {
            self.work.push(VisitAction::AssignLhs { lhs, access });
        }
        if let NodeSlot::Present(rhs) = schemas::child_by_field(self.nodes, node, GoField::Right) {
            self.work.push(VisitAction::Visit(rhs));
        }
    }

    /// Enqueue a `var_spec` or `const_spec`, declaring local bindings when nested inside a scope.
    fn step_local_value_spec(&mut self, node: GoNode, bind_kind: GoBindingKind) {
        if self.buf.scope_stack.len() > 1_usize {
            self.work.push(VisitAction::DeclareLocalValueSpec {
                node,
                kind: bind_kind,
            });
        }
        if let NodeSlot::Present(val) = schemas::child_by_field(self.nodes, node, GoField::Value) {
            self.work.push(VisitAction::Visit(val));
        }
        if let NodeSlot::Present(ty) = schemas::child_by_field(self.nodes, node, GoField::Type) {
            self.work.push(VisitAction::Visit(ty));
        }
    }

    /// Visit a `type_spec` or `type_alias` and declare local type bindings before its body.
    fn step_local_type_spec(&mut self, node: GoNode) {
        if self.buf.scope_stack.len() > 1_usize
            && let NodeSlot::Present(name) =
                schemas::child_by_field(self.nodes, node, GoField::Name)
        {
            self.declare_name(
                name,
                node,
                Cow::Borrowed(go_scope::text_of(self.nodes, name, self.source).0),
                GoBindingKind::Type,
            );
        }
        if let NodeSlot::Present(tparams) =
            schemas::child_by_field(self.nodes, node, GoField::TypeParameters)
        {
            let scope_id = self.enter_scope(node);
            debug_assert!(scope_id > 0_u32, "nested type scope id must be non-zero");
            let (nodes, source) = (self.nodes, self.source);
            go_scope::for_each_type_param_name(nodes, tparams, |name, decl| {
                self.declare_name(
                    name,
                    decl,
                    Cow::Borrowed(go_scope::text_of(nodes, name, source).0),
                    GoBindingKind::Type,
                );
            });
            self.work.push(VisitAction::ExitScope);
            if let NodeSlot::Present(ty) = schemas::child_by_field(self.nodes, node, GoField::Type)
            {
                self.work.push(VisitAction::Visit(ty));
            }
            bindings_scope::push_type_param_constraints(self.nodes, tparams, &mut self.work);
        } else if let NodeSlot::Present(ty) =
            schemas::child_by_field(self.nodes, node, GoField::Type)
        {
            self.work.push(VisitAction::Visit(ty));
        } else {
            // Type spec without body.
        }
    }

    /// Enter a `type_switch_statement` scope, declaring its optional alias binding first.
    fn step_type_switch(&mut self, node: GoNode) {
        let scope_id = self.enter_scope(node);
        debug_assert!(
            scope_id > 0_u32,
            "nested type-switch scope id must be non-zero"
        );
        if let NodeSlot::Present(alias) = schemas::child_by_field(self.nodes, node, GoField::Alias)
        {
            self.declare_name(
                alias,
                node,
                Cow::Borrowed(go_scope::text_of(self.nodes, alias, self.source).0),
                GoBindingKind::Var,
            );
        }
        self.work.push(VisitAction::ExitScope);
        bindings_scope::push_children(self.nodes, node, &mut self.work);
    }

    /// Enqueue a `composite_literal` body and type expression.
    fn step_composite_literal(&mut self, node: GoNode) {
        if let NodeSlot::Present(body) = schemas::child_by_field(self.nodes, node, GoField::Body) {
            if bindings_scope::composite_has_expr_keys(self.nodes, node) == Flag::Raised {
                self.work.push(VisitAction::VisitExprKeyLiteralBody(body));
            } else {
                self.work.push(VisitAction::VisitStructLiteralBody(body));
            }
        }
        if let NodeSlot::Present(ty) = schemas::child_by_field(self.nodes, node, GoField::Type) {
            self.work.push(VisitAction::Visit(ty));
        }
    }
}
