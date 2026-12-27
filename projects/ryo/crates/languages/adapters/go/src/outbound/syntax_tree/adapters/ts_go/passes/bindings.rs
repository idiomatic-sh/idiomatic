//! Lazy pure Go lexical scope and binding resolution pass backed directly by `LexicalScopeServicePort`.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    CollectedBindings, GoBindingKind, GoGrammarTables, IdentSlice, MappedNode, SourceText, TsChild,
};
use super::bindings_scope::{self, ScopeNameTracker, VisitAction};
use super::go_scope::{self, ResolvedImport};
use crate::domain::nodes::types::Node;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, NameText, Offset};
use std::borrow::Cow;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Single lexical namespace for Go declarations in a block.
const GO_NAMESPACE: NamespaceId = NamespaceId(0);

/// Initial worklist capacity avoiding early reallocations during iterative binding traversal.
const WORK_STACK_INIT_CAP: usize = 64_usize;

/// Pure Go lexical scope and binding walker feeding `LexicalScopeServicePort` directly during traversal.
struct BindingWalker<'ast, 'scope, S> {
    /// Borrowed Go source text.
    source: SourceText<'ast>,
    /// BOM byte offset shift.
    bom: Offset,
    /// Precomputed grammar lookup tables.
    tables: &'ast GoGrammarTables,
    /// Shared lexical scope service populated directly without intermediate event buffering.
    scope: &'scope mut S,
    /// Reusable flat stack tracking names declared in the active lexical scope.
    names: ScopeNameTracker<'ast>,
    /// O(1) declaration anchor span -> raw `TsNode` handle (field code resolved lazily on query).
    anchors: FxHashMap<ByteSpan, TsNode<'ast>>,
    /// O(1) scope-creating `TsNode::id()` -> `LexicalScopeId` for lazy `ScopeId` queries.
    scope_by_node: FxHashMap<usize, LexicalScopeId>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Explicit iterative worklist stack eliminating call-stack recursion.
    work: Vec<VisitAction<'ast>>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
}

/// Populate `scope` directly with pure Go lexical scopes and bindings, returning anchors and scope map.
pub(in super::super) fn collect_bindings<'ast, S>(
    root: TsNode<'ast>,
    source: SourceText<'ast>,
    bom: Offset,
    tables: &'ast GoGrammarTables,
    scope: &mut S,
) -> CollectedBindings<'ast>
where
    S: LexicalScopeServicePort,
{
    let mut scope_spans = FxHashSet::default();
    scope_spans.extend([schemas::node_span(root, bom)]);
    let mut walker = BindingWalker {
        source,
        bom,
        tables,
        scope,
        names: ScopeNameTracker::new(),
        anchors: FxHashMap::default(),
        scope_by_node: FxHashMap::default(),
        scope_spans,
        work: Vec::with_capacity(WORK_STACK_INIT_CAP),
        synth_scope: 0_u32,
    };
    let mut cursor = root.walk();
    walker.hoist_file_declarations(root);
    bindings_scope::push_children(root, tables, &mut cursor, &mut walker.work);
    walker.drain_work(&mut cursor);
    CollectedBindings {
        anchors: walker.anchors,
        scope_by_node: walker.scope_by_node,
    }
}

impl<'tree, S> BindingWalker<'tree, '_, S>
where
    S: LexicalScopeServicePort,
{
    /// Enter a child lexical scope for `node` and return its [`LexicalScopeId`].
    fn enter_scope(&mut self, node: TsNode<'tree>) -> LexicalScopeId {
        let raw_span = schemas::node_span(node, self.bom);
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = self.synth_scope.saturating_add(1_u32);
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope)),
                end: Offset::from(u32::MAX),
            }
        };
        self.names.push_scope();
        let scope_id = self.scope.push_scope(scope_span);
        self.scope_by_node.extend([(node.id(), scope_id)]);
        scope_id
    }

    /// Exit the active child lexical scope.
    fn exit_scope(&mut self) {
        self.names.pop_scope();
        let LexicalScopeId(_) = self.scope.pop_scope();
    }

    /// Declare a symbol in the active lexical scope and register its raw declaration anchor.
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
        let node_span = schemas::node_span(anchor, self.bom);
        match self.scope.declare(DeclSpec {
            namespace: GO_NAMESPACE,
            name: NameText::from(name.as_ref()),
            kind: NameText::from(<&'static str>::from(kind)),
            decl_span,
            node_span,
            placement: DeclPlacement::CurrentScope,
        }) {
            DeclOutcome::Primary(_) | DeclOutcome::Redeclared(_) => {}
        }
        let is_primary = self.names.insert_in_current(name);
        if is_primary == Flag::Raised {
            self.anchors.extend([(node_span, anchor)]);
        }
    }

    /// Record a reference occurrence (`Read`, `Write`, `ReadWrite`, or `Type`) on `node`.
    #[inline]
    fn record_use(&mut self, node: TsNode<'tree>, access: BindingAccess) {
        let name = go_scope::text_of(node, self.source);
        if name.0.is_empty() || name.0 == BLANK_IDENT {
            return;
        }
        match self.scope.record_ref(RefSpec {
            namespace: GO_NAMESPACE,
            name: NameText::from(name.0),
            span: schemas::node_span(node, self.bom),
            access,
            builtin: bindings_scope::builtin_status(name),
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    }

    /// Hoist top-level package declarations (Go package-block declarations are mutually visible).
    fn hoist_file_declarations(&mut self, root: TsNode<'tree>) {
        let mut cursor = root.walk();
        for child in root.named_children(&mut cursor) {
            let MappedNode::Known(kind) = go_scope::kind_of(child, self.tables) else {
                continue;
            };
            if kind == Node::ImportDeclaration {
                self.hoist_import_decl(child);
            } else if kind == Node::FunctionDeclaration {
                if let TsChild::Present(name) = schemas::child_of(child, self.tables.fields.name) {
                    self.declare(
                        name,
                        child,
                        go_scope::text_of(name, self.source),
                        GoBindingKind::Function,
                    );
                }
            } else if kind == Node::VarDeclaration {
                self.hoist_value_decl(child, GoBindingKind::Var);
            } else if kind == Node::ConstDeclaration {
                self.hoist_value_decl(child, GoBindingKind::Const);
            } else if kind == Node::TypeDeclaration {
                self.hoist_type_decl(child);
            } else {
                // Other top-level nodes do not hoist package bindings.
            }
        }
    }

    /// Hoist package imports into file scope using the shared import-identity resolver.
    fn hoist_import_decl(&mut self, decl: TsNode<'tree>) {
        let source = self.source;
        let tables = self.tables;
        go_scope::for_each_import_spec(decl, tables, |spec| {
            if let ResolvedImport::Bound {
                local_name,
                ident_node,
                ..
            } = go_scope::resolve_import_spec(spec, source, tables)
            {
                self.declare_name(ident_node, spec, local_name, GoBindingKind::Import);
            }
        });
    }

    /// Hoist top-level `var` or `const` specs.
    fn hoist_value_decl(&mut self, decl: TsNode<'tree>, kind: GoBindingKind) {
        let tables = self.tables;
        let source = self.source;
        let mut spec_cursor = decl.walk();
        go_scope::for_each_decl_value_spec(decl, tables, |spec| {
            go_scope::for_each_value_spec_name(spec, tables, &mut spec_cursor, |name| {
                self.declare(name, spec, go_scope::text_of(name, source), kind);
            });
        });
    }

    /// Hoist top-level `type` declarations.
    fn hoist_type_decl(&mut self, decl: TsNode<'tree>) {
        let tables = self.tables;
        let source = self.source;
        go_scope::for_each_type_spec(decl, tables, |name, spec| {
            self.declare(
                name,
                spec,
                go_scope::text_of(name, source),
                GoBindingKind::Type,
            );
        });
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
                    self.declare_param_list_names(list, kind, cursor);
                }
                VisitAction::BindShortVarLhs { lhs, anchor } => {
                    self.bind_short_var_lhs(lhs, anchor, cursor);
                }
                VisitAction::AssignLhs { lhs, access } => {
                    self.step_assign_lhs(lhs, access, cursor);
                }
                VisitAction::RangeOrReceiveLhs { node, lhs } => {
                    self.step_range_or_receive_lhs(node, lhs, cursor);
                }
                VisitAction::DeclareLocalValueSpec { node, kind } => {
                    self.declare_local_value_spec(node, kind, cursor);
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

    /// Declare all named parameter bindings in `list` into the active callable scope.
    fn declare_param_list_names(
        &mut self,
        list: TsNode<'tree>,
        kind: GoBindingKind,
        cursor: &mut TreeCursor<'tree>,
    ) {
        let tables = self.tables;
        let source = self.source;
        go_scope::for_each_param_decl_name(list, tables, cursor, |name, param| {
            self.declare(name, param, go_scope::text_of(name, source), kind);
        });
    }

    /// Declare all generic type parameter names in `list` into the active scope.
    fn declare_type_param_names(&mut self, list: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        let tables = self.tables;
        let source = self.source;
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
        if let Some(pushed) = self.work.get_mut(start..) {
            pushed.reverse();
        }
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
        if self.names.contains_in_current(name.0) == Flag::Raised {
            self.record_use(item, BindingAccess::Write);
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
                if let Some(inner) = target.named_child(0_u32) {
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
        if let Some(pushed) = self.work.get_mut(start..) {
            pushed.reverse();
        }
    }

    /// Process LHS targets of a `range_clause` or `receive_statement`.
    fn step_range_or_receive_lhs(
        &mut self,
        node: TsNode<'tree>,
        lhs: TsNode<'tree>,
        cursor: &mut TreeCursor<'tree>,
    ) {
        if go_scope::has_define_token(node, self.tables, cursor) == Flag::Raised {
            self.bind_short_var_lhs(lhs, node, cursor);
        } else {
            self.step_assign_lhs(lhs, BindingAccess::Write, cursor);
        }
    }

    /// Visit a function, method, or closure using Go's unified parameter+body lexical scope.
    fn step_callable(&mut self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        let parts = go_scope::callable_parts(node, self.tables);
        let scope_id = self.enter_scope(node);
        if let TsChild::Present(body) = parts.body {
            self.scope_by_node.extend([(body.id(), scope_id)]);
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

    /// Declare local `var_spec` or `const_spec` identifiers into the active nested scope.
    fn declare_local_value_spec(
        &mut self,
        node: TsNode<'tree>,
        kind: GoBindingKind,
        cursor: &mut TreeCursor<'tree>,
    ) {
        let tables = self.tables;
        let source = self.source;
        go_scope::for_each_value_spec_name(node, tables, cursor, |name| {
            self.declare(name, node, go_scope::text_of(name, source), kind);
        });
    }

    /// Enqueue an assignment statement (`=` vs compound `+=`, `-=`, etc.).
    fn step_assignment(&mut self, node: TsNode<'tree>) {
        let access = match schemas::child_of(node, self.tables.fields.operator) {
            TsChild::Present(op_node) if op_node.kind_id() == self.tables.assign_kind_id.0 => {
                BindingAccess::Write
            }
            TsChild::Present(_) | TsChild::Absent => BindingAccess::ReadWrite,
        };
        if let TsChild::Present(lhs) = schemas::child_of(node, self.tables.fields.left) {
            self.work.push(VisitAction::AssignLhs { lhs, access });
        }
        if let TsChild::Present(rhs) = schemas::child_of(node, self.tables.fields.right) {
            self.work.push(VisitAction::Visit(rhs));
        }
    }

    /// Enqueue a `var_spec` or `const_spec`, declaring local bindings when nested inside a scope.
    fn step_local_value_spec(&mut self, node: TsNode<'tree>, kind: Node) {
        if self.names.in_nested_scope() == Flag::Raised {
            let bind_kind = if kind == Node::VarSpec {
                GoBindingKind::Var
            } else {
                GoBindingKind::Const
            };
            self.work.push(VisitAction::DeclareLocalValueSpec {
                node,
                kind: bind_kind,
            });
        }
        if let TsChild::Present(val) = schemas::child_of(node, self.tables.fields.value) {
            self.work.push(VisitAction::Visit(val));
        }
        if let TsChild::Present(ty) = schemas::child_of(node, self.tables.fields.ty) {
            self.work.push(VisitAction::Visit(ty));
        }
    }

    /// Visit local `var`, `const`, `type`, `range`, `receive`, or short-var declarations.
    fn step_decl_or_stmt(
        &mut self,
        node: TsNode<'tree>,
        kind: Node,
        cursor: &mut TreeCursor<'tree>,
    ) {
        if kind == Node::ShortVarDeclaration {
            if let TsChild::Present(lhs) = schemas::child_of(node, self.tables.fields.left) {
                self.work
                    .push(VisitAction::BindShortVarLhs { lhs, anchor: node });
            }
            if let TsChild::Present(rhs) = schemas::child_of(node, self.tables.fields.right) {
                self.work.push(VisitAction::Visit(rhs));
            }
        } else if matches!(kind, Node::RangeClause | Node::ReceiveStatement) {
            if let TsChild::Present(lhs) = schemas::child_of(node, self.tables.fields.left) {
                self.work.push(VisitAction::RangeOrReceiveLhs { node, lhs });
            }
            if let TsChild::Present(rhs) = schemas::child_of(node, self.tables.fields.right) {
                self.work.push(VisitAction::Visit(rhs));
            }
        } else if kind == Node::AssignmentStatement {
            self.step_assignment(node);
        } else if matches!(kind, Node::IncStatement | Node::DecStatement) {
            if let Some(operand) = node.named_child(0_u32) {
                self.visit_assign_target(operand, BindingAccess::ReadWrite);
            }
        } else if matches!(kind, Node::VarSpec | Node::ConstSpec) {
            self.step_local_value_spec(node, kind);
        } else if matches!(kind, Node::TypeSpec | Node::TypeAlias) {
            self.step_local_type_spec(node, cursor);
        } else if kind == Node::CompositeLiteral {
            if let TsChild::Present(body) = schemas::child_of(node, self.tables.fields.body) {
                if bindings_scope::composite_has_expr_keys(node, self.tables) == Flag::Raised {
                    self.work.push(VisitAction::VisitExprKeyLiteralBody(body));
                } else {
                    self.work.push(VisitAction::VisitStructLiteralBody(body));
                }
            }
            if let TsChild::Present(ty) = schemas::child_of(node, self.tables.fields.ty) {
                self.work.push(VisitAction::Visit(ty));
            }
        } else if kind == Node::FieldDeclaration {
            if let TsChild::Present(ty) = schemas::child_of(node, self.tables.fields.ty) {
                self.work.push(VisitAction::Visit(ty));
            }
        } else if !matches!(kind, Node::ImportDeclaration | Node::PackageClause) {
            bindings_scope::push_children(node, self.tables, cursor, &mut self.work);
        } else {
            // Imports and package clause carry no executable uses.
        }
    }

    /// Visit a `type_spec` or `type_alias` and declare local type bindings before its body.
    fn step_local_type_spec(&mut self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        // Per Go spec, a local type identifier enters scope at the identifier in its TypeSpec,
        // before its own type definition, enabling recursive local types (`type T struct { next *T }`).
        if self.names.in_nested_scope() == Flag::Raised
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
            let LexicalScopeId(_) = self.enter_scope(node);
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
        } else if let TsChild::Present(ty) = schemas::child_of(node, self.tables.fields.ty) {
            self.work.push(VisitAction::Visit(ty));
        } else {
            // Type declaration without body type.
        }
    }

    /// Process one Go AST node iteratively, recording scopes and identifier occurrences.
    fn step_visit(&mut self, node: TsNode<'tree>, cursor: &mut TreeCursor<'tree>) {
        let kind_idx = usize::from(node.kind_id());
        let Some(&MappedNode::Known(kind)) = self.tables.node_by_id.get(kind_idx) else {
            return;
        };
        if kind == Node::Identifier {
            self.record_use(node, BindingAccess::Read);
            return;
        }
        if kind == Node::TypeIdentifier {
            self.record_use(node, BindingAccess::Type);
            return;
        }
        if matches!(self.tables.leaf_by_id.get(kind_idx), Some(&Flag::Raised))
            || matches!(
                kind,
                Node::InterpretedStringLiteral
                    | Node::RawStringLiteral
                    | Node::ImportDeclaration
                    | Node::PackageClause
                    | Node::BreakStatement
                    | Node::ContinueStatement
                    | Node::GotoStatement
            )
        {
            return;
        }
        if kind == Node::SelectorExpression {
            if let TsChild::Present(operand) = schemas::child_of(node, self.tables.fields.operand) {
                self.work.push(VisitAction::Visit(operand));
            }
            return;
        }
        if kind == Node::QualifiedType {
            if let TsChild::Present(pkg) = schemas::child_of(node, self.tables.fields.package) {
                self.record_use(pkg, BindingAccess::Read);
            }
            return;
        }
        if matches!(
            kind,
            Node::FunctionDeclaration | Node::MethodDeclaration | Node::FuncLiteral
        ) {
            self.step_callable(node, cursor);
            return;
        }
        if matches!(
            kind,
            Node::Block
                | Node::IfStatement
                | Node::ForStatement
                | Node::ExpressionSwitchStatement
                | Node::TypeSwitchStatement
                | Node::SelectStatement
                | Node::ExpressionCase
                | Node::TypeCase
                | Node::DefaultCase
                | Node::CommunicationCase
        ) {
            let LexicalScopeId(_) = self.enter_scope(node);
            if kind == Node::TypeSwitchStatement
                && let TsChild::Present(alias) = schemas::child_of(node, self.tables.fields.alias)
            {
                self.declare(
                    alias,
                    node,
                    go_scope::text_of(alias, self.source),
                    GoBindingKind::Var,
                );
            }
            self.work.push(VisitAction::ExitScope);
            bindings_scope::push_children(node, self.tables, cursor, &mut self.work);
            return;
        }
        self.step_decl_or_stmt(node, kind, cursor);
    }
}
