//! Lazy O(depth) Go import qualification (`pkg.Sym` -> `"import/path.Sym"`) over flat Go nodes.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
#[cfg(test)]
use super::super::types::GoScanCount;
use super::super::types::{
    GoLocalName, GoNode, IdentSlice, ImportPath, NodeSlot, QualifiedParts, QualifiedQuery,
    QualifiedState, QualifiedTarget, ScopeShadowKey, ScopeShadowKind, SourceText,
};
use super::go_scope::{self, NodeKindLookup, ResolvedImport};
#[cfg(test)]
use core::cell::Cell;
use core::cell::{RefCell, RefMut};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};
use ryo_parser::tree::types::FlatNode;
use ryo_parser_go::{Field, NodeKind, Operator};

/// Extract `(pkg, member)` slices from a Go `selector_expression` or `qualified_type` node.
#[inline]
pub(in super::super) fn extract_parts<'a>(
    nodes: &[FlatNode<NodeKind, Field>],
    node: GoNode,
    source: SourceText<'a>,
) -> QualifiedParts<'a> {
    match go_scope::kind_of(nodes, node) {
        NodeKindLookup::Known(NodeKind::SelectorExpression) => {
            if let NodeSlot::Present(operand) = schemas::child_by_field(nodes, node, Field::Operand)
                && go_scope::kind_of(nodes, operand) == NodeKindLookup::Known(NodeKind::Identifier)
                && let NodeSlot::Present(field) = schemas::child_by_field(nodes, node, Field::Field)
            {
                QualifiedParts::Parts {
                    pkg: go_scope::text_of(nodes, operand, source),
                    member: go_scope::text_of(nodes, field, source),
                }
            } else {
                QualifiedParts::Inapplicable
            }
        }
        NodeKindLookup::Known(NodeKind::QualifiedType) => {
            if let NodeSlot::Present(pkg) = schemas::child_by_field(nodes, node, Field::Package)
                && let NodeSlot::Present(name) = schemas::child_by_field(nodes, node, Field::Name)
            {
                QualifiedParts::Parts {
                    pkg: go_scope::text_of(nodes, pkg, source),
                    member: go_scope::text_of(nodes, name, source),
                }
            } else {
                QualifiedParts::Inapplicable
            }
        }
        NodeKindLookup::Known(_) | NodeKindLookup::Absent => QualifiedParts::Inapplicable,
    }
}

/// Stateful collector assembling top-level file imports and package-level declarations.
struct GoImportCollector<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<NodeKind, Field>],
    /// Borrowed Go source text.
    source: SourceText<'a>,
    /// File-level imported package local name -> canonical import path.
    imports: FxHashMap<GoLocalName<'a>, ImportPath<'a>>,
    /// Non-blank top-level package declaration names that shadow file imports.
    file_decls: Vec<IdentSlice<'a>>,
}

impl GoImportCollector<'_> {
    /// Insert resolved imports from one `import_declaration`.
    fn collect_imports_from_decl(&mut self, decl: GoNode) {
        for spec in go_scope::import_specs(self.nodes, decl) {
            if let ResolvedImport::Bound {
                local_name,
                import_path,
                ..
            } = go_scope::resolve_import_spec(self.nodes, spec, self.source)
            {
                drop(self.imports.insert(local_name, import_path));
            }
        }
    }

    /// Push non-blank value declaration names from one `var_declaration` or `const_declaration`.
    fn collect_value_decl_names(&mut self, decl: GoNode) {
        for item in go_scope::decl_value_spec_names(self.nodes, decl) {
            let name = go_scope::text_of(self.nodes, item.name, self.source);
            if name.0 != BLANK_IDENT {
                self.file_decls.push(name);
            }
        }
    }

    /// Push non-blank type declaration names from one `type_declaration`.
    fn collect_type_decl_names(&mut self, decl: GoNode) {
        for spec_entry in go_scope::type_specs(self.nodes, decl) {
            let ident = go_scope::text_of(self.nodes, spec_entry.name, self.source);
            if ident.0 != BLANK_IDENT {
                self.file_decls.push(ident);
            }
        }
    }
}

/// Collect top-level file imports (minus package-level shadowing decls) without walking function bodies.
pub(in super::super) fn collect_file_imports<'a>(
    nodes: &'a [FlatNode<NodeKind, Field>],
    source: SourceText<'a>,
) -> QualifiedState<'a> {
    let mut collector = GoImportCollector {
        nodes,
        source,
        imports: FxHashMap::with_hasher(FxBuildHasher),
        file_decls: Vec::with_capacity(16_usize),
    };
    for entry in go_scope::children(nodes, GoNode(0_u32)) {
        let kind = entry.flat.kind();
        if kind == NodeKind::ImportDeclaration {
            collector.collect_imports_from_decl(entry.node);
        } else if kind == NodeKind::FunctionDeclaration {
            if let NodeSlot::Present(name) = schemas::child_by_field(nodes, entry.node, Field::Name)
            {
                collector
                    .file_decls
                    .push(go_scope::text_of(nodes, name, source));
            }
        } else if matches!(kind, NodeKind::VarDeclaration | NodeKind::ConstDeclaration) {
            collector.collect_value_decl_names(entry.node);
        } else if kind == NodeKind::TypeDeclaration {
            collector.collect_type_decl_names(entry.node);
        } else {
            // Other top-level items do not introduce package-level bindings.
        }
    }
    if !collector.imports.is_empty() {
        for decl_name in collector.file_decls {
            drop(collector.imports.remove(&go_scope::local_name(decl_name)));
        }
    }
    QualifiedState {
        imports: collector.imports,
        scope_shadows: RefCell::new(FxHashMap::with_hasher(FxBuildHasher)),
        shadow_offsets: RefCell::new(FxHashMap::with_hasher(FxBuildHasher)),
        #[cfg(test)]
        scanned_items: Cell::new(GoScanCount(0_usize)),
    }
}

/// Resolve an unshadowed import-qualified `(import_path, member)` pair without allocation.
#[inline]
pub(in super::super) fn resolve_qualified<'s, 'a>(
    state: &'s QualifiedState<'a>,
    query: QualifiedQuery<'a>,
) -> QualifiedTarget<'s, 'a> {
    let Some(import_path) = state.imports.get(&go_scope::local_name(query.pkg)) else {
        return QualifiedTarget::Absent;
    };
    let nodes = query.nodes;
    let parents = query.parents;
    let operators = query.operators;
    let pkg = query.pkg;
    let Some(&qflat) = nodes.get(schemas::u32_to_usize(query.node.0)) else {
        return QualifiedTarget::Found {
            import_path,
            member: query.member,
        };
    };
    let query_byte = Offset::from(u32::from(qflat.start()));
    let source = query.source;

    let mut child = query.node;
    while child.0 != 0_u32 {
        let Some(&parent_idx) = parents.get(schemas::u32_to_usize(child.0)) else {
            break;
        };
        let parent = GoNode(u32::from(parent_idx));
        if parent.0 == 0_u32 {
            break;
        }
        let NodeKindLookup::Known(kind) = go_scope::kind_of(nodes, parent) else {
            child = parent;
            continue;
        };
        let shadowed = if kind == NodeKind::StatementList {
            statement_list_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if matches!(
            kind,
            NodeKind::FunctionDeclaration | NodeKind::MethodDeclaration | NodeKind::FuncLiteral
        ) {
            callable_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if matches!(kind, NodeKind::VarSpecList | NodeKind::ConstDeclaration) {
            spec_list_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if kind == NodeKind::TypeDeclaration {
            type_decl_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if matches!(
            kind,
            NodeKind::IfStatement
                | NodeKind::ExpressionSwitchStatement
                | NodeKind::TypeSwitchStatement
        ) {
            if_or_switch_shadows(nodes, parent, child, kind, pkg, source)
        } else if kind == NodeKind::ForStatement {
            for_statement_shadows(nodes, operators, parent, child, pkg, source)
        } else if kind == NodeKind::ForClause {
            if let NodeSlot::Present(init) =
                schemas::child_by_field(nodes, parent, Field::Initializer)
                && child != init
                && go_scope::kind_of(nodes, init)
                    == NodeKindLookup::Known(NodeKind::ShortVarDeclaration)
            {
                lhs_declares(nodes, init, pkg, source)
            } else {
                Flag::Lowered
            }
        } else if kind == NodeKind::CommunicationCase {
            if let NodeSlot::Present(comm) =
                schemas::child_by_field(nodes, parent, Field::Communication)
                && child != comm
                && go_scope::kind_of(nodes, comm)
                    == NodeKindLookup::Known(NodeKind::ReceiveStatement)
                && go_scope::has_define_token(operators, comm) == Flag::Raised
            {
                lhs_declares(nodes, comm, pkg, source)
            } else {
                Flag::Lowered
            }
        } else {
            Flag::Lowered
        };
        if shadowed == Flag::Raised {
            return QualifiedTarget::Absent;
        }
        child = parent;
    }
    QualifiedTarget::Found {
        import_path,
        member: query.member,
    }
}

/// Increment the test-only scanned-item counter when indexing a scope node.
#[inline]
fn count_scanned_item(state: &QualifiedState<'_>) {
    #[cfg(test)]
    state.scanned_items.set(GoScanCount(
        state.scanned_items.get().0.saturating_add(1_usize),
    ));
    let QualifiedState { .. } = state;
}

/// Start byte offset of `node`, or `0` if out of bounds.
#[inline]
fn node_start_or_zero(nodes: &[FlatNode<NodeKind, Field>], node: GoNode) -> Offset {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => Offset::from(u32::from(flat.start())),
        None => Offset::from(0_u32),
    }
}

/// Per-scope earliest-declaration collector writing into [`QualifiedState::shadow_offsets`].
struct GoShadowMap<'a, 's> {
    /// File-level imported package names.
    imports: &'s FxHashMap<GoLocalName<'a>, ImportPath<'a>>,
    /// Scope AST node currently being indexed.
    scope: GoNode,
    /// Shared flat map from `(scope, name)` -> earliest visibility byte offset.
    offsets: RefMut<'s, FxHashMap<ScopeShadowKey<'a>, Offset>>,
    /// Raised once any declaration in `scope` shadows an imported package name.
    found_any: Flag,
}

impl<'a> GoShadowMap<'a, '_> {
    /// Record that local `name` becomes visible at `visible_at` if it matches a file import.
    #[inline]
    fn record(&mut self, name: IdentSlice<'a>, visible_at: Offset) {
        if name.0 == BLANK_IDENT || !self.imports.contains_key(&go_scope::local_name(name)) {
            return;
        }
        self.found_any = Flag::Raised;
        let key = ScopeShadowKey {
            scope: self.scope,
            name,
        };
        if let Some(existing) = self.offsets.get_mut(&key) {
            if visible_at < *existing {
                *existing = visible_at;
            }
        } else {
            self.offsets.extend([(key, visible_at)]);
        }
    }

    /// Record import-shadowing identifiers declared on a `short_var_declaration` LHS.
    fn record_short_var_shadows(
        &mut self,
        nodes: &[FlatNode<NodeKind, Field>],
        lhs: GoNode,
        end_byte: Offset,
        source: SourceText<'a>,
    ) {
        for item in go_scope::short_var_idents(nodes, lhs) {
            self.record(go_scope::text_of(nodes, item, source), end_byte);
        }
    }

    /// Record import-shadowing identifiers declared in a local `var_declaration` or `const_declaration`.
    fn record_value_decl_shadows(
        &mut self,
        nodes: &[FlatNode<NodeKind, Field>],
        decl: GoNode,
        end_byte: Offset,
        source: SourceText<'a>,
    ) {
        for item in go_scope::decl_value_spec_names(nodes, decl) {
            self.record(go_scope::text_of(nodes, item.name, source), end_byte);
        }
    }

    /// Record import-shadowing identifiers declared in a local `type_declaration`.
    fn record_type_decl_shadows(
        &mut self,
        nodes: &[FlatNode<NodeKind, Field>],
        decl: GoNode,
        source: SourceText<'a>,
    ) {
        for spec_entry in go_scope::type_specs(nodes, decl) {
            let start = match nodes.get(schemas::u32_to_usize(spec_entry.decl.0)) {
                Some(&flat) => Offset::from(u32::from(flat.start())),
                None => Offset::from(0_u32),
            };
            self.record(go_scope::text_of(nodes, spec_entry.name, source), start);
        }
    }

    /// Record import-shadowing identifiers declared in one `var_spec` or `const_spec`.
    fn record_spec_names(
        &mut self,
        nodes: &[FlatNode<NodeKind, Field>],
        spec: GoNode,
        visible_at: Offset,
        source: SourceText<'a>,
    ) {
        for name_node in go_scope::children_with_field(nodes, spec, Field::Name) {
            self.record(go_scope::text_of(nodes, name_node, source), visible_at);
        }
    }
}

/// Check whether `pkg` is shadowed at `query_byte` in a cached scope entry in O(1).
#[inline]
fn shadows_at(
    state: &QualifiedState<'_>,
    scope_node: GoNode,
    kind: ScopeShadowKind,
    pkg: IdentSlice<'_>,
    query_byte: Offset,
) -> Flag {
    match kind {
        ScopeShadowKind::Clean => Flag::Lowered,
        ScopeShadowKind::HasShadows => {
            let key = ScopeShadowKey {
                scope: scope_node,
                name: pkg,
            };
            match state.shadow_offsets.borrow().get(&key) {
                Some(&visible_at) if visible_at <= query_byte => Flag::Raised,
                Some(_) | None => Flag::Lowered,
            }
        }
    }
}

/// Cache `scope_node` indexing status and return whether `pkg` is already visible at `query_byte`.
fn finish_scope_cache<'a>(
    state: &QualifiedState<'a>,
    shadows: GoShadowMap<'a, '_>,
    pkg: IdentSlice<'_>,
    query_byte: Offset,
) -> Flag {
    let scope_node = shadows.scope;
    let (entry, hit) = if shadows.found_any == Flag::Lowered {
        (ScopeShadowKind::Clean, Flag::Lowered)
    } else {
        let key = ScopeShadowKey {
            scope: scope_node,
            name: pkg,
        };
        let hit = match shadows.offsets.get(&key) {
            Some(&visible_at) if visible_at <= query_byte => Flag::Raised,
            Some(_) | None => Flag::Lowered,
        };
        (ScopeShadowKind::HasShadows, hit)
    };
    drop(shadows);
    state
        .scope_shadows
        .borrow_mut()
        .extend([(scope_node, entry)]);
    hit
}

/// Check whether an `if`, `expression_switch`, or `type_switch` header shadows `pkg`.
fn if_or_switch_shadows(
    nodes: &[FlatNode<NodeKind, Field>],
    parent: GoNode,
    child: GoNode,
    kind: NodeKind,
    pkg: IdentSlice<'_>,
    source: SourceText<'_>,
) -> Flag {
    if let NodeSlot::Present(init) = schemas::child_by_field(nodes, parent, Field::Initializer)
        && child != init
        && go_scope::kind_of(nodes, init) == NodeKindLookup::Known(NodeKind::ShortVarDeclaration)
        && lhs_declares(nodes, init, pkg, source) == Flag::Raised
    {
        return Flag::Raised;
    }
    if kind == NodeKind::TypeSwitchStatement
        && matches!(
            go_scope::kind_of(nodes, child),
            NodeKindLookup::Known(NodeKind::TypeCase | NodeKind::DefaultCase)
        )
        && let NodeSlot::Present(alias) = schemas::child_by_field(nodes, parent, Field::Alias)
        && go_scope::text_of(nodes, alias, source) == pkg
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Check cached O(1) direct import-shadowing declarations in `stmt_list` visible at `query_byte`.
fn statement_list_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<NodeKind, Field>],
    stmt_list: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(&cached) = state.scope_shadows.borrow().get(&stmt_list) {
        return shadows_at(state, stmt_list, cached, pkg, query_byte);
    }
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        scope: stmt_list,
        offsets: state.shadow_offsets.borrow_mut(),
        found_any: Flag::Lowered,
    };
    for entry in go_scope::children(nodes, stmt_list) {
        count_scanned_item(state);
        let kind = entry.flat.kind();
        let end_byte = Offset::from(u32::from(entry.flat.end()));
        if kind == NodeKind::ShortVarDeclaration {
            if let NodeSlot::Present(lhs) = schemas::child_by_field(nodes, entry.node, Field::Left)
            {
                shadows.record_short_var_shadows(nodes, lhs, end_byte, source);
            }
        } else if matches!(kind, NodeKind::VarDeclaration | NodeKind::ConstDeclaration) {
            shadows.record_value_decl_shadows(nodes, entry.node, end_byte, source);
        } else if kind == NodeKind::TypeDeclaration {
            shadows.record_type_decl_shadows(nodes, entry.node, source);
        } else {
            // Non-declaration statements do not introduce block-level bindings.
        }
    }
    finish_scope_cache(state, shadows, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped `var (...)` / `const (...)` spec lists.
fn spec_list_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<NodeKind, Field>],
    list: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(&cached) = state.scope_shadows.borrow().get(&list) {
        return shadows_at(state, list, cached, pkg, query_byte);
    }
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        scope: list,
        offsets: state.shadow_offsets.borrow_mut(),
        found_any: Flag::Lowered,
    };
    for entry in go_scope::children(nodes, list) {
        if matches!(entry.flat.kind(), NodeKind::VarSpec | NodeKind::ConstSpec) {
            count_scanned_item(state);
            let visible_at = Offset::from(u32::from(entry.flat.end()));
            shadows.record_spec_names(nodes, entry.node, visible_at, source);
        }
    }
    finish_scope_cache(state, shadows, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped local `type (...)` declarations.
fn type_decl_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<NodeKind, Field>],
    decl: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(&cached) = state.scope_shadows.borrow().get(&decl) {
        return shadows_at(state, decl, cached, pkg, query_byte);
    }
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        scope: decl,
        offsets: state.shadow_offsets.borrow_mut(),
        found_any: Flag::Lowered,
    };
    for spec_entry in go_scope::type_specs(nodes, decl) {
        count_scanned_item(state);
        let start = node_start_or_zero(nodes, spec_entry.decl);
        shadows.record(go_scope::text_of(nodes, spec_entry.name, source), start);
    }
    finish_scope_cache(state, shadows, pkg, query_byte)
}

/// Check cached O(1) import-shadowing type params and body-scoped receiver/param/result bindings.
fn callable_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<NodeKind, Field>],
    callable: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(&cached) = state.scope_shadows.borrow().get(&callable) {
        return shadows_at(state, callable, cached, pkg, query_byte);
    }
    let parts = go_scope::callable_parts(nodes, callable);
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        scope: callable,
        offsets: state.shadow_offsets.borrow_mut(),
        found_any: Flag::Lowered,
    };

    if let NodeSlot::Present(tparams) = parts.type_parameters {
        let visible_at = node_start_or_zero(nodes, tparams);
        for item in go_scope::type_param_names(nodes, tparams) {
            count_scanned_item(state);
            shadows.record(go_scope::text_of(nodes, item.name, source), visible_at);
        }
    }

    if let NodeSlot::Present(body) = parts.body {
        let body_start = node_start_or_zero(nodes, body);
        if let NodeSlot::Present(recv) = parts.receiver {
            for item in go_scope::param_decl_names(nodes, recv) {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, item.name, source), body_start);
            }
        }
        if let NodeSlot::Present(params) = parts.parameters {
            for item in go_scope::param_decl_names(nodes, params) {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, item.name, source), body_start);
            }
        }
        if let NodeSlot::Present(result) = parts.result
            && go_scope::kind_of(nodes, result) == NodeKindLookup::Known(NodeKind::ParameterList)
        {
            for item in go_scope::param_decl_names(nodes, result) {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, item.name, source), body_start);
            }
        }
    }

    finish_scope_cache(state, shadows, pkg, query_byte)
}

/// Check whether a `for_statement` header (`for_clause` or `range_clause`) shadows `pkg` inside its body.
fn for_statement_shadows(
    nodes: &[FlatNode<NodeKind, Field>],
    operators: &[Operator],
    for_stmt: GoNode,
    child: GoNode,
    pkg: IdentSlice<'_>,
    source: SourceText<'_>,
) -> Flag {
    let mut header_node = NodeSlot::Absent;
    for entry in go_scope::children(nodes, for_stmt) {
        if entry.node != child
            && matches!(
                entry.flat.kind(),
                NodeKind::ForClause | NodeKind::RangeClause
            )
        {
            header_node = NodeSlot::Present(entry.node);
        }
    }
    let NodeSlot::Present(header) = header_node else {
        return Flag::Lowered;
    };
    let NodeKindLookup::Known(kind) = go_scope::kind_of(nodes, header) else {
        return Flag::Lowered;
    };
    if kind == NodeKind::ForClause {
        if let NodeSlot::Present(init) = schemas::child_by_field(nodes, header, Field::Initializer)
            && go_scope::kind_of(nodes, init)
                == NodeKindLookup::Known(NodeKind::ShortVarDeclaration)
            && lhs_declares(nodes, init, pkg, source) == Flag::Raised
        {
            return Flag::Raised;
        }
    } else if kind == NodeKind::RangeClause
        && go_scope::has_define_token(operators, header) == Flag::Raised
        && lhs_declares(nodes, header, pkg, source) == Flag::Raised
    {
        return Flag::Raised;
    } else {
        // Non-binding clause.
    }
    Flag::Lowered
}

/// Check whether `node`'s `left` expression list contains an `identifier` equal to `pkg`.
fn lhs_declares(
    nodes: &[FlatNode<NodeKind, Field>],
    node: GoNode,
    pkg: IdentSlice<'_>,
    source: SourceText<'_>,
) -> Flag {
    let NodeSlot::Present(lhs) = schemas::child_by_field(nodes, node, Field::Left) else {
        return Flag::Lowered;
    };
    for item in go_scope::short_var_idents(nodes, lhs) {
        if go_scope::text_of(nodes, item, source) == pkg {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
