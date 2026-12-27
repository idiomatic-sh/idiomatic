//! Lazy pure Go lexical scope and binding resolution pass populating reusable `GoBindingsBuf`.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    BindingNodeAction, GoBindingKind, GoBindingsBuf, GoGrammarTables, GoOccurrence, GoSymbol,
    IdentSlice, MappedNode, SourceText, TsChild,
};
use super::bindings_scope::{self, ActiveDeclOutcome, ActiveLookup, ActiveScopeTable, VisitAction};
use super::go_scope::{self, ResolvedImport};
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{Flag, Offset};
use std::borrow::Cow;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Initial worklist capacity avoiding early reallocations during iterative binding traversal.
const WORK_STACK_INIT_CAP: usize = 48_usize;

/// Next-node action inside [`BindingWalker::step_visit`] avoiding worklist churn on single-child chains.
enum VisitNext<'tree> {
    /// Current node finished; return to the worklist.
    Done,
    /// Continue immediately with `node` without pushing and popping `work`.
    Continue(TsNode<'tree>),
}

/// Pure Go lexical scope and binding walker populating reusable [`GoBindingsBuf`] in one pass.
struct BindingWalker<'ast, 'buf> {
    /// Borrowed Go source text.
    source: SourceText<'ast>,
    /// BOM byte offset shift.
    bom: Offset,
    /// Precomputed grammar lookup tables.
    tables: &'ast GoGrammarTables,
    /// Reusable worker-local flat binding tables populated directly during traversal.
    buf: &'buf mut GoBindingsBuf,
    /// Flat O(1) active-symbol table with undo log (zero per-scope hash maps, zero `Box<str>`).
    active: ActiveScopeTable<'ast>,
    /// Explicit iterative worklist stack eliminating call-stack recursion.
    work: Vec<VisitAction<'ast>>,
    /// Next dense lexical scope id to allocate (`0` is reserved for file/package root scope).
    next_scope_id: u32,
}

/// Populate `buf` directly with pure Go lexical scopes and bindings, reusing `cursor` and `buf` storage.
pub(in super::super) fn collect_bindings<'ast>(
    root: TsNode<'ast>,
    source: SourceText<'ast>,
    bom: Offset,
    tables: &'ast GoGrammarTables,
    cursor: &mut TreeCursor<'ast>,
    buf: &mut GoBindingsBuf,
) {
    buf.scope_stack.push(0_u32);
    let mut walker = BindingWalker {
        source,
        bom,
        tables,
        buf,
        active: ActiveScopeTable::new(),
        work: Vec::with_capacity(WORK_STACK_INIT_CAP),
        next_scope_id: 1_u32,
    };
    walker.hoist_file_declarations(root, cursor);
    bindings_scope::push_children(root, tables, cursor, &mut walker.work);
    walker.drain_work(cursor);
}

impl<'tree> BindingWalker<'tree, '_> {
    /// Currently active lexical scope id (`0` is file/package root scope).
    #[inline]
    fn current_scope(&self) -> u32 {
        self.buf.scope_stack.last().copied().unwrap_or(0_u32)
    }

    /// Whether the walker is currently inside a nested scope below file/package scope `0`.
    #[inline]
    fn in_nested_scope(&self) -> Flag {
        if self.buf.scope_stack.len() > 1_usize {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Enter a child lexical scope for `node` and return its dense scope id.
    #[inline]
    fn enter_scope(&mut self, node: TsNode<'tree>) -> u32 {
        let scope_id = self.next_scope_id;
        self.next_scope_id = self.next_scope_id.saturating_add(1_u32);
        self.buf.scope_stack.push(scope_id);
        self.buf.undo_marks.push(self.active.mark());
        match self.buf.scope_by_node.insert(node.id(), scope_id) {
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

    /// Declare a borrowed symbol name in the active lexical scope.
    #[inline]
    fn declare(
        &mut self,
        ident: TsNode<'tree>,
        anchor: TsNode<'tree>,
        name: IdentSlice<'tree>,
        kind: GoBindingKind,
    ) {
        self.declare_name(ident, anchor, Cow::Borrowed(name.0), kind);
    }

    /// Declare a borrowed or owned symbol name in the active lexical scope.
    fn declare_name(
        &mut self,
        ident: TsNode<'tree>,
        anchor: TsNode<'tree>,
        name: Cow<'tree, str>,
        kind: GoBindingKind,
    ) {
        if name.is_empty() || name.as_ref() == BLANK_IDENT {
            return;
        }
        let decl_span = schemas::node_span(ident, self.bom);
        let cur_scope = self.current_scope();
        let next_sym = u32::try_from(self.buf.symbols.len()).unwrap_or(u32::MAX);
        match self.active.bind(name, next_sym, cur_scope) {
            ActiveDeclOutcome::Redeclared(existing_sym) => {
                if let Ok(idx) = usize::try_from(existing_sym)
                    && let Some(sym) = self.buf.symbols.get_mut(idx)
                {
                    sym.writes = sym.writes.saturating_add(1_u32);
                    sym.has_additional = Flag::Raised;
                }
                self.buf.extra_decls.push((existing_sym, decl_span));
                match self.buf.occurrences.insert(
                    decl_span,
                    GoOccurrence::Symbol {
                        id: existing_sym,
                        access: BindingAccess::Declaration,
                    },
                ) {
                    Some(_) | None => {}
                }
            }
            ActiveDeclOutcome::Primary(shadowed) => {
                let depth = u16::try_from(self.buf.scope_stack.len().saturating_sub(1_usize))
                    .unwrap_or(u16::MAX);
                let anchor_start = u32::try_from(anchor.start_byte()).unwrap_or(u32::MAX);
                let anchor_end = u32::try_from(anchor.end_byte()).unwrap_or(u32::MAX);
                self.buf.symbols.push(GoSymbol {
                    anchor_id: anchor.id(),
                    primary: decl_span,
                    anchor_start,
                    anchor_end,
                    reads: 0_u32,
                    writes: 0_u32,
                    shadowed,
                    depth,
                    kind,
                    has_additional: Flag::Lowered,
                });
                match self.buf.occurrences.insert(
                    decl_span,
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
    fn record_use(&mut self, node: TsNode<'tree>, access: BindingAccess) {
        let name = go_scope::text_of(node, self.source);
        if name.0.is_empty() || name.0 == BLANK_IDENT {
            return;
        }
        let span = schemas::node_span(node, self.bom);
        let occ = match self.active.lookup(name.0) {
            ActiveLookup::Found(binding) => {
                if let Ok(idx) = usize::try_from(binding.sym)
                    && let Some(sym) = self.buf.symbols.get_mut(idx)
                {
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
                BuiltinStatus::User => GoOccurrence::Unbound(access),
            },
        };
        match self.buf.occurrences.insert(span, occ) {
            Some(_) | None => {}
        }
    }

    /// Hoist top-level package declarations reusing `cursor` (Go package-block decls are mutually visible).
    fn hoist_file_declarations(&mut self, root: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        cursor.reset(root);
        if !cursor.goto_first_child() {
            return;
        }
        let source = self.source;
        let tables = self.tables;
        loop {
            let child = cursor.node();
            if child.is_named()
                && let MappedNode::Known(kind) = go_scope::kind_of(child, tables)
            {
                if kind == Node::ImportDeclaration {
                    go_scope::visit_import_specs_at_cursor(tables, cursor, |spec| {
                        if let ResolvedImport::Bound {
                            local_name,
                            ident_node,
                            ..
                        } = go_scope::resolve_import_spec(spec, source, tables)
                        {
                            self.declare_name(ident_node, spec, local_name, GoBindingKind::Import);
                        }
                    });
                } else if kind == Node::FunctionDeclaration {
                    if let TsChild::Present(name) = schemas::child_of(child, tables.fields.name) {
                        self.declare(
                            name,
                            child,
                            go_scope::text_of(name, source),
                            GoBindingKind::Function,
                        );
                    }
                } else if matches!(kind, Node::VarDeclaration | Node::ConstDeclaration) {
                    let bind_kind = if kind == Node::VarDeclaration {
                        GoBindingKind::Var
                    } else {
                        GoBindingKind::Const
                    };
                    go_scope::visit_decl_value_spec_names_at_cursor(
                        tables,
                        cursor,
                        |name, spec| {
                            self.declare(name, spec, go_scope::text_of(name, source), bind_kind);
                        },
                    );
                } else if kind == Node::TypeDeclaration {
                    go_scope::visit_type_specs_at_cursor(tables, cursor, |name, spec| {
                        self.declare(
                            name,
                            spec,
                            go_scope::text_of(name, source),
                            GoBindingKind::Type,
                        );
                    });
                } else {
                    // Other top-level nodes do not hoist package bindings.
                }
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }

    /// Reverse newly pushed worklist actions from `start..` when more than one item was enqueued.
    #[inline]
    fn reverse_work_from(&mut self, start: usize) {
        if self.work.len() > start.saturating_add(1_usize)
            && let Some(pushed) = self.work.get_mut(start..)
        {
            pushed.reverse();
        }
    }

    /// Drain the explicit worklist stack iteratively until the entire AST has been visited.
    fn drain_work(&mut self, cursor: &mut TreeCursor<'tree>) {
        while let Some(action) = self.work.pop() {
            match action {
                VisitAction::Visit(node) => self.step_visit(node, cursor),
                VisitAction::VisitChildren(node) => {
                    bindings_scope::push_children(node, self.tables, cursor, &mut self.work);
                }
                VisitAction::ExitScope => self.exit_scope(),
                VisitAction::DeclareParamList { list, kind } => {
                    let (tables, source) = (self.tables, self.source);
                    go_scope::for_each_param_decl_name(list, tables, cursor, |name, param| {
                        self.declare(name, param, go_scope::text_of(name, source), kind);
                    });
                }
                VisitAction::BindShortVarAnchor(anchor) => {
                    if let TsChild::Present(lhs) =
                        schemas::child_of(anchor, self.tables.fields.left)
                    {
                        self.bind_short_var_lhs(lhs, anchor, cursor);
                    }
                }
                VisitAction::AssignLhs { lhs, access } => {
                    self.step_assign_lhs(lhs, access, cursor);
                }
                VisitAction::RangeOrReceiveNode(node) => {
                    if let TsChild::Present(lhs) = schemas::child_of(node, self.tables.fields.left)
                    {
                        if go_scope::has_define_token(node, self.tables, cursor) == Flag::Raised {
                            self.bind_short_var_lhs(lhs, node, cursor);
                        } else {
                            self.step_assign_lhs(lhs, BindingAccess::Write, cursor);
                        }
                    }
                }
                VisitAction::DeclareLocalValueSpec { node, kind } => {
                    let (tables, source) = (self.tables, self.source);
                    go_scope::for_each_value_spec_name(node, tables, cursor, |name| {
                        self.declare(name, node, go_scope::text_of(name, source), kind);
                    });
                }
                VisitAction::VisitExprKeyLiteralBody(body) => {
                    bindings_scope::push_expr_key_literal_body(
                        body,
                        self.tables,
                        cursor,
                        &mut self.work,
                    );
                }
                VisitAction::VisitStructLiteralBody(body) => {
                    bindings_scope::push_struct_literal_body(
                        body,
                        self.tables,
                        cursor,
                        &mut self.work,
                    );
                }
            }
        }
    }

    /// Declare all generic type parameter names in `list` into the active scope.
    fn declare_type_param_names(&mut self, list: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        let (tables, source) = (self.tables, self.source);
        go_scope::for_each_type_param_name(list, tables, cursor, |name, decl| {
            self.declare(
                name,
                decl,
                go_scope::text_of(name, source),
                GoBindingKind::Type,
            );
        });
    }

    /// Handle `lhs := rhs` (Go declares if not yet in innermost scope, else writes).
    fn bind_short_var_lhs(
        &mut self,
        lhs: TsNode<'tree>,
        anchor: TsNode<'tree>,
        cursor: &mut TreeCursor<'tree>,
    ) {
        cursor.reset(lhs);
        if !cursor.goto_first_child() {
            return;
        }
        let start = self.work.len();
        loop {
            let item = cursor.node();
            if item.is_named() {
                self.bind_short_var_item(item, anchor);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        self.reverse_work_from(start);
    }

    /// Bind one named LHS item of `lhs := rhs` (declaring new vars, writing existing vars).
    fn bind_short_var_item(&mut self, item: TsNode<'tree>, anchor: TsNode<'tree>) {
        if go_scope::kind_of(item, self.tables) != MappedNode::Known(Node::Identifier) {
            self.work.push(VisitAction::Visit(item));
            return;
        }
        let name = go_scope::text_of(item, self.source);
        if name.0 == BLANK_IDENT {
            return;
        }
        let cur_scope = self.current_scope();
        if let ActiveLookup::Found(binding) = self.active.lookup(name.0)
            && binding.scope == cur_scope
        {
            if let Ok(idx) = usize::try_from(binding.sym)
                && let Some(sym) = self.buf.symbols.get_mut(idx)
            {
                sym.writes = sym.writes.saturating_add(1_u32);
            }
            match self.buf.occurrences.insert(
                schemas::node_span(item, self.bom),
                GoOccurrence::Symbol {
                    id: binding.sym,
                    access: BindingAccess::Write,
                },
            ) {
                Some(_) | None => {}
            }
        } else {
            self.declare(item, anchor, name, GoBindingKind::Var);
        }
    }

    /// Visit an assignment target expression (`x = 1`, `x += 1`, `a[i] = 1`, `s.f = 1`, `*p = 1`).
    fn visit_assign_target(&mut self, mut target: TsNode<'tree>, access: BindingAccess) {
        loop {
            let MappedNode::Known(kind) = go_scope::kind_of(target, self.tables) else {
                return;
            };
            if kind == Node::Identifier {
                self.record_use(target, access);
                return;
            }
            if kind == Node::ParenthesizedExpression {
                if let TsChild::Present(inner) =
                    go_scope::first_non_comment_named_child(target, self.tables)
                {
                    target = inner;
                    continue;
                }
                return;
            }
            self.work.push(VisitAction::Visit(target));
            return;
        }
    }

    /// Visit every named target on an assignment LHS expression list.
    fn step_assign_lhs(
        &mut self,
        lhs: TsNode<'tree>,
        access: BindingAccess,
        cursor: &mut TreeCursor<'tree>,
    ) {
        let start = self.work.len();
        cursor.reset(lhs);
        if cursor.goto_first_child() {
            loop {
                let item = cursor.node();
                if item.is_named() {
                    self.visit_assign_target(item, access);
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        self.reverse_work_from(start);
    }

    /// Visit a function, method, or closure using Go's unified parameter+body lexical scope.
    fn step_callable(&mut self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        let parts = go_scope::callable_parts(node, self.tables);
        let scope_id = self.enter_scope(node);
        if let TsChild::Present(body) = parts.body {
            match self.buf.scope_by_node.insert(body.id(), scope_id) {
                Some(_) | None => {}
            }
        }

        // 1. Generic type parameters enter scope first (visible in constraints, signature, body).
        if let TsChild::Present(tparams) = parts.type_parameters {
            self.declare_type_param_names(tparams, cursor);
        }

        // Push remaining stages in reverse execution order onto the LIFO worklist:
        // (6) exit scope, (5) body children, (4) declare receiver/param/result names,
        // (3) visit signature types, (2) visit generic type parameter constraints.
        self.work.push(VisitAction::ExitScope);
        if let TsChild::Present(body) = parts.body {
            self.work.push(VisitAction::VisitChildren(body));
        }
        if let TsChild::Present(result) = parts.result
            && go_scope::kind_of(result, self.tables) == MappedNode::Known(Node::ParameterList)
        {
            self.work.push(VisitAction::DeclareParamList {
                list: result,
                kind: GoBindingKind::Result,
            });
        }
        if let TsChild::Present(params) = parts.parameters {
            self.work.push(VisitAction::DeclareParamList {
                list: params,
                kind: GoBindingKind::Parameter,
            });
        }
        if let TsChild::Present(recv) = parts.receiver {
            self.work.push(VisitAction::DeclareParamList {
                list: recv,
                kind: GoBindingKind::Receiver,
            });
        }
        if let TsChild::Present(result) = parts.result {
            if go_scope::kind_of(result, self.tables) == MappedNode::Known(Node::ParameterList) {
                bindings_scope::push_param_list_types(result, self.tables, cursor, &mut self.work);
            } else {
                self.work.push(VisitAction::Visit(result));
            }
        }
        if let TsChild::Present(params) = parts.parameters {
            bindings_scope::push_param_list_types(params, self.tables, cursor, &mut self.work);
        }
        if let TsChild::Present(recv) = parts.receiver {
            bindings_scope::push_param_list_types(recv, self.tables, cursor, &mut self.work);
        }
        if let TsChild::Present(tparams) = parts.type_parameters {
            bindings_scope::push_type_param_constraints(
                tparams,
                self.tables,
                cursor,
                &mut self.work,
            );
        }
    }

    /// Enqueue an assignment statement (`=` vs compound `+=`, `-=`, etc.).
    fn step_assignment(&mut self, node: TsNode<'tree>) -> VisitNext<'tree> {
        let access = match schemas::child_of(node, self.tables.fields.operator) {
            TsChild::Present(op_node) if op_node.kind_id() == self.tables.assign_kind_id.0 => {
                BindingAccess::Write
            }
            TsChild::Present(_) | TsChild::Absent => BindingAccess::ReadWrite,
        };
        if let TsChild::Present(lhs) = schemas::child_of(node, self.tables.fields.left) {
            self.work.push(VisitAction::AssignLhs { lhs, access });
        }
        match schemas::child_of(node, self.tables.fields.right) {
            TsChild::Present(rhs) => VisitNext::Continue(rhs),
            TsChild::Absent => VisitNext::Done,
        }
    }

    /// Enqueue a `var_spec` or `const_spec`, declaring local bindings when nested inside a scope.
    fn step_local_value_spec(
        &mut self,
        node: TsNode<'tree>,
        bind_kind: GoBindingKind,
    ) -> VisitNext<'tree> {
        if self.in_nested_scope() == Flag::Raised {
            self.work.push(VisitAction::DeclareLocalValueSpec {
                node,
                kind: bind_kind,
            });
        }
        if let TsChild::Present(val) = schemas::child_of(node, self.tables.fields.value) {
            self.work.push(VisitAction::Visit(val));
        }
        match schemas::child_of(node, self.tables.fields.ty) {
            TsChild::Present(ty) => VisitNext::Continue(ty),
            TsChild::Absent => VisitNext::Done,
        }
    }

    /// Visit a `type_spec` or `type_alias` and declare local type bindings before its body.
    fn step_local_type_spec(
        &mut self,
        node: TsNode<'tree>,
        cursor: &mut TreeCursor<'tree>,
    ) -> VisitNext<'tree> {
        // Per Go spec, a local type identifier enters scope at the identifier in its TypeSpec,
        // before its own type definition, enabling recursive local types (`type T struct { next *T }`).
        if self.in_nested_scope() == Flag::Raised
            && let TsChild::Present(name) = schemas::child_of(node, self.tables.fields.name)
        {
            self.declare(
                name,
                node,
                go_scope::text_of(name, self.source),
                GoBindingKind::Type,
            );
        }
        if let TsChild::Present(tparams) =
            schemas::child_of(node, self.tables.fields.type_parameters)
        {
            let scope_id = self.enter_scope(node);
            debug_assert!(scope_id > 0_u32, "nested type scope id must be non-zero");
            self.declare_type_param_names(tparams, cursor);
            self.work.push(VisitAction::ExitScope);
            if let TsChild::Present(ty) = schemas::child_of(node, self.tables.fields.ty) {
                self.work.push(VisitAction::Visit(ty));
            }
            bindings_scope::push_type_param_constraints(
                tparams,
                self.tables,
                cursor,
                &mut self.work,
            );
            VisitNext::Done
        } else {
            match schemas::child_of(node, self.tables.fields.ty) {
                TsChild::Present(ty) => VisitNext::Continue(ty),
                TsChild::Absent => VisitNext::Done,
            }
        }
    }

    /// Enter a `type_switch_statement` scope, declaring its optional alias binding first.
    fn step_type_switch(&mut self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        let scope_id = self.enter_scope(node);
        debug_assert!(
            scope_id > 0_u32,
            "nested type-switch scope id must be non-zero"
        );
        if let TsChild::Present(alias) = schemas::child_of(node, self.tables.fields.alias) {
            self.declare(
                alias,
                node,
                go_scope::text_of(alias, self.source),
                GoBindingKind::Var,
            );
        }
        self.work.push(VisitAction::ExitScope);
        bindings_scope::push_children(node, self.tables, cursor, &mut self.work);
    }

    /// Enqueue a `composite_literal` body and return its type expression to visit immediately.
    fn step_composite_literal(&mut self, node: TsNode<'tree>) -> VisitNext<'tree> {
        if let TsChild::Present(body) = schemas::child_of(node, self.tables.fields.body) {
            if bindings_scope::composite_has_expr_keys(node, self.tables) == Flag::Raised {
                self.work.push(VisitAction::VisitExprKeyLiteralBody(body));
            } else {
                self.work.push(VisitAction::VisitStructLiteralBody(body));
            }
        }
        match schemas::child_of(node, self.tables.fields.ty) {
            TsChild::Present(ty) => VisitNext::Continue(ty),
            TsChild::Absent => VisitNext::Done,
        }
    }

    /// Unwrap a parenthesized expression skipping any leading Go comments.
    #[inline]
    fn step_paren(&self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) -> VisitNext<'tree> {
        match go_scope::first_non_comment_named_child_with_cursor(node, self.tables, cursor) {
            TsChild::Present(inner) => VisitNext::Continue(inner),
            TsChild::Absent => VisitNext::Done,
        }
    }

    /// Record a read-write access on the operand of an `inc_statement` / `dec_statement`.
    #[inline]
    fn step_inc_dec(&mut self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        if let TsChild::Present(operand) =
            go_scope::first_non_comment_named_child_with_cursor(node, self.tables, cursor)
        {
            self.visit_assign_target(operand, BindingAccess::ReadWrite);
        }
    }

    /// Process one Go AST node iteratively using one O(1) action table and single-child tail loop.
    fn step_visit(&mut self, mut node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        loop {
            let Some(&action) = self
                .tables
                .binding_action_by_id
                .get(usize::from(node.kind_id()))
            else {
                return;
            };
            let next = match action {
                BindingNodeAction::Skip => return,
                BindingNodeAction::Children => {
                    bindings_scope::push_children(node, self.tables, cursor, &mut self.work);
                    return;
                }
                BindingNodeAction::Ident => {
                    self.record_use(node, BindingAccess::Read);
                    return;
                }
                BindingNodeAction::TypeIdent => {
                    self.record_use(node, BindingAccess::Type);
                    return;
                }
                BindingNodeAction::Selector => {
                    match schemas::child_of(node, self.tables.fields.operand) {
                        TsChild::Present(operand) => VisitNext::Continue(operand),
                        TsChild::Absent => VisitNext::Done,
                    }
                }
                BindingNodeAction::Paren => self.step_paren(node, cursor),
                BindingNodeAction::QualifiedType => {
                    if let TsChild::Present(pkg) =
                        schemas::child_of(node, self.tables.fields.package)
                    {
                        self.record_use(pkg, BindingAccess::Read);
                    }
                    return;
                }
                BindingNodeAction::Callable => {
                    self.step_callable(node, cursor);
                    return;
                }
                BindingNodeAction::BlockScope => {
                    let scope_id = self.enter_scope(node);
                    debug_assert!(scope_id > 0_u32, "nested block scope id must be non-zero");
                    self.work.push(VisitAction::ExitScope);
                    bindings_scope::push_children(node, self.tables, cursor, &mut self.work);
                    return;
                }
                BindingNodeAction::TypeSwitch => {
                    self.step_type_switch(node, cursor);
                    return;
                }
                BindingNodeAction::ShortVar => {
                    self.work.push(VisitAction::BindShortVarAnchor(node));
                    match schemas::child_of(node, self.tables.fields.right) {
                        TsChild::Present(rhs) => VisitNext::Continue(rhs),
                        TsChild::Absent => VisitNext::Done,
                    }
                }
                BindingNodeAction::RangeOrReceive => {
                    self.work.push(VisitAction::RangeOrReceiveNode(node));
                    match schemas::child_of(node, self.tables.fields.right) {
                        TsChild::Present(rhs) => VisitNext::Continue(rhs),
                        TsChild::Absent => VisitNext::Done,
                    }
                }
                BindingNodeAction::Assign => self.step_assignment(node),
                BindingNodeAction::IncDec => {
                    self.step_inc_dec(node, cursor);
                    return;
                }
                BindingNodeAction::VarSpec => self.step_local_value_spec(node, GoBindingKind::Var),
                BindingNodeAction::ConstSpec => {
                    self.step_local_value_spec(node, GoBindingKind::Const)
                }
                BindingNodeAction::TypeSpec => self.step_local_type_spec(node, cursor),
                BindingNodeAction::CompositeLiteral => self.step_composite_literal(node),
                BindingNodeAction::FieldDecl => {
                    match schemas::child_of(node, self.tables.fields.ty) {
                        TsChild::Present(ty) => VisitNext::Continue(ty),
                        TsChild::Absent => VisitNext::Done,
                    }
                }
            };
            match next {
                VisitNext::Continue(child) => node = child,
                VisitNext::Done => return,
            }
        }
    }
}
