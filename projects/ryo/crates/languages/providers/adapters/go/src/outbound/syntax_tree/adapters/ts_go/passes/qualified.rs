//! Lazy O(depth) Go import qualification (`pkg.Sym` -> `"import/path.Sym"`) over flat Go nodes.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
#[cfg(test)]
use super::super::types::GoScanCount;
use super::super::types::{
    GoLocalName, GoNode, IdentSlice, ImportPath, NodeSlot, QualifiedParts, QualifiedQuery,
    QualifiedState, QualifiedTarget, ScopeShadows, SourceText,
};
use super::go_scope::{self, NodeKindLookup, ResolvedImport};
#[cfg(test)]
use core::cell::Cell;
use core::cell::RefCell;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};
use ryo_parser::FlatNode;
use ryo_parser_go::{GoField, GoNodeKind, GoOperator};

/// Extract `(pkg, member)` slices from a Go `selector_expression` or `qualified_type` node.
#[inline]
pub(in super::super) fn extract_parts<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'a>,
) -> QualifiedParts<'a> {
    match go_scope::kind_of(nodes, node) {
        NodeKindLookup::Known(GoNodeKind::SelectorExpression) => {
            if let NodeSlot::Present(operand) =
                schemas::child_by_field(nodes, node, GoField::Operand)
                && go_scope::kind_of(nodes, operand)
                    == NodeKindLookup::Known(GoNodeKind::Identifier)
                && let NodeSlot::Present(field) =
                    schemas::child_by_field(nodes, node, GoField::Field)
            {
                QualifiedParts::Parts {
                    pkg: go_scope::text_of(nodes, operand, source),
                    member: go_scope::text_of(nodes, field, source),
                }
            } else {
                QualifiedParts::Inapplicable
            }
        }
        NodeKindLookup::Known(GoNodeKind::QualifiedType) => {
            if let NodeSlot::Present(pkg) = schemas::child_by_field(nodes, node, GoField::Package)
                && let NodeSlot::Present(name) = schemas::child_by_field(nodes, node, GoField::Name)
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
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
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
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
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
        if kind == GoNodeKind::ImportDeclaration {
            collector.collect_imports_from_decl(entry.node);
        } else if kind == GoNodeKind::FunctionDeclaration {
            if let NodeSlot::Present(name) =
                schemas::child_by_field(nodes, entry.node, GoField::Name)
            {
                collector
                    .file_decls
                    .push(go_scope::text_of(nodes, name, source));
            }
        } else if matches!(
            kind,
            GoNodeKind::VarDeclaration | GoNodeKind::ConstDeclaration
        ) {
            collector.collect_value_decl_names(entry.node);
        } else if kind == GoNodeKind::TypeDeclaration {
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
        let shadowed = if kind == GoNodeKind::StatementList {
            statement_list_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if matches!(
            kind,
            GoNodeKind::FunctionDeclaration
                | GoNodeKind::MethodDeclaration
                | GoNodeKind::FuncLiteral
        ) {
            callable_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if matches!(kind, GoNodeKind::VarSpecList | GoNodeKind::ConstDeclaration) {
            spec_list_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if kind == GoNodeKind::TypeDeclaration {
            type_decl_shadows(state, nodes, parent, query_byte, pkg, source)
        } else if matches!(
            kind,
            GoNodeKind::IfStatement
                | GoNodeKind::ExpressionSwitchStatement
                | GoNodeKind::TypeSwitchStatement
        ) {
            if_or_switch_shadows(nodes, parent, child, kind, pkg, source)
        } else if kind == GoNodeKind::ForStatement {
            for_statement_shadows(nodes, operators, parent, child, pkg, source)
        } else if kind == GoNodeKind::ForClause {
            if let NodeSlot::Present(init) =
                schemas::child_by_field(nodes, parent, GoField::Initializer)
                && child != init
                && go_scope::kind_of(nodes, init)
                    == NodeKindLookup::Known(GoNodeKind::ShortVarDeclaration)
            {
                lhs_declares(nodes, init, pkg, source)
            } else {
                Flag::Lowered
            }
        } else if kind == GoNodeKind::CommunicationCase {
            if let NodeSlot::Present(comm) =
                schemas::child_by_field(nodes, parent, GoField::Communication)
                && child != comm
                && go_scope::kind_of(nodes, comm)
                    == NodeKindLookup::Known(GoNodeKind::ReceiveStatement)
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
fn node_start_or_zero(nodes: &[FlatNode<GoNodeKind, GoField>], node: GoNode) -> Offset {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => Offset::from(u32::from(flat.start())),
        None => Offset::from(0_u32),
    }
}

/// Per-scope earliest-declaration collector mapping imported names to earliest visibility byte.
struct GoShadowMap<'a, 's> {
    /// File-level imported package names.
    imports: &'s FxHashMap<GoLocalName<'a>, ImportPath<'a>>,
    /// Earliest byte offset at which each shadowed package name becomes visible in this scope.
    decls: FxHashMap<IdentSlice<'a>, Offset>,
}

impl<'a> GoShadowMap<'a, '_> {
    /// Record that local `name` becomes visible at `visible_at` if it matches a file import.
    #[inline]
    fn record(&mut self, name: IdentSlice<'a>, visible_at: Offset) {
        if name.0 == BLANK_IDENT || !self.imports.contains_key(&go_scope::local_name(name)) {
            return;
        }
        if let Some(existing) = self.decls.get_mut(&name) {
            if visible_at < *existing {
                *existing = visible_at;
            }
        } else {
            self.decls.extend([(name, visible_at)]);
        }
    }

    /// Record import-shadowing identifiers declared on a `short_var_declaration` LHS.
    fn record_short_var_shadows(
        &mut self,
        nodes: &[FlatNode<GoNodeKind, GoField>],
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
        nodes: &[FlatNode<GoNodeKind, GoField>],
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
        nodes: &[FlatNode<GoNodeKind, GoField>],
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
        nodes: &[FlatNode<GoNodeKind, GoField>],
        spec: GoNode,
        visible_at: Offset,
        source: SourceText<'a>,
    ) {
        for name_node in go_scope::children_with_field(nodes, spec, GoField::Name) {
            self.record(go_scope::text_of(nodes, name_node, source), visible_at);
        }
    }
}

/// Check whether `pkg` is shadowed at `query_byte` in a cached [`ScopeShadows`] entry in O(1).
#[inline]
fn shadows_at(entry: &ScopeShadows<'_>, pkg: IdentSlice<'_>, query_byte: Offset) -> Flag {
    match entry {
        ScopeShadows::Clean => Flag::Lowered,
        ScopeShadows::EarliestByName(by_name) => match by_name.get(&pkg) {
            Some(&visible_at) if visible_at <= query_byte => Flag::Raised,
            Some(_) | None => Flag::Lowered,
        },
    }
}

/// Cache `decls` under `scope_node` and return whether `pkg` is already visible at `query_byte`.
fn finish_scope_cache<'a>(
    state: &QualifiedState<'a>,
    scope_node: GoNode,
    decls: FxHashMap<IdentSlice<'a>, Offset>,
    pkg: IdentSlice<'_>,
    query_byte: Offset,
) -> Flag {
    let hit = match decls.get(&pkg) {
        Some(&visible_at) if visible_at <= query_byte => Flag::Raised,
        Some(_) | None => Flag::Lowered,
    };
    let entry = if decls.is_empty() {
        ScopeShadows::Clean
    } else {
        ScopeShadows::EarliestByName(decls)
    };
    state
        .scope_shadows
        .borrow_mut()
        .extend([(scope_node, entry)]);
    hit
}

/// Check whether an `if`, `expression_switch`, or `type_switch` header shadows `pkg`.
fn if_or_switch_shadows(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    parent: GoNode,
    child: GoNode,
    kind: GoNodeKind,
    pkg: IdentSlice<'_>,
    source: SourceText<'_>,
) -> Flag {
    if let NodeSlot::Present(init) = schemas::child_by_field(nodes, parent, GoField::Initializer)
        && child != init
        && go_scope::kind_of(nodes, init) == NodeKindLookup::Known(GoNodeKind::ShortVarDeclaration)
        && lhs_declares(nodes, init, pkg, source) == Flag::Raised
    {
        return Flag::Raised;
    }
    if kind == GoNodeKind::TypeSwitchStatement
        && matches!(
            go_scope::kind_of(nodes, child),
            NodeKindLookup::Known(GoNodeKind::TypeCase | GoNodeKind::DefaultCase)
        )
        && let NodeSlot::Present(alias) = schemas::child_by_field(nodes, parent, GoField::Alias)
        && go_scope::text_of(nodes, alias, source) == pkg
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Check cached O(1) direct import-shadowing declarations in `stmt_list` visible at `query_byte`.
fn statement_list_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<GoNodeKind, GoField>],
    stmt_list: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&stmt_list) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };
    for entry in go_scope::children(nodes, stmt_list) {
        count_scanned_item(state);
        let kind = entry.flat.kind();
        let end_byte = Offset::from(u32::from(entry.flat.end()));
        if kind == GoNodeKind::ShortVarDeclaration {
            if let NodeSlot::Present(lhs) =
                schemas::child_by_field(nodes, entry.node, GoField::Left)
            {
                shadows.record_short_var_shadows(nodes, lhs, end_byte, source);
            }
        } else if matches!(
            kind,
            GoNodeKind::VarDeclaration | GoNodeKind::ConstDeclaration
        ) {
            shadows.record_value_decl_shadows(nodes, entry.node, end_byte, source);
        } else if kind == GoNodeKind::TypeDeclaration {
            shadows.record_type_decl_shadows(nodes, entry.node, source);
        } else {
            // Non-declaration statements do not introduce block-level bindings.
        }
    }
    finish_scope_cache(state, stmt_list, shadows.decls, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped `var (...)` / `const (...)` spec lists.
fn spec_list_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<GoNodeKind, GoField>],
    list: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&list) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };
    for entry in go_scope::children(nodes, list) {
        if matches!(
            entry.flat.kind(),
            GoNodeKind::VarSpec | GoNodeKind::ConstSpec
        ) {
            count_scanned_item(state);
            let visible_at = Offset::from(u32::from(entry.flat.end()));
            shadows.record_spec_names(nodes, entry.node, visible_at, source);
        }
    }
    finish_scope_cache(state, list, shadows.decls, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped local `type (...)` declarations.
fn type_decl_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<GoNodeKind, GoField>],
    decl: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&decl) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };
    for spec_entry in go_scope::type_specs(nodes, decl) {
        count_scanned_item(state);
        let start = node_start_or_zero(nodes, spec_entry.decl);
        shadows.record(go_scope::text_of(nodes, spec_entry.name, source), start);
    }
    finish_scope_cache(state, decl, shadows.decls, pkg, query_byte)
}

/// Check cached O(1) import-shadowing type params and body-scoped receiver/param/result bindings.
fn callable_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[FlatNode<GoNodeKind, GoField>],
    callable: GoNode,
    query_byte: Offset,
    pkg: IdentSlice<'_>,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&callable) {
        return shadows_at(cached, pkg, query_byte);
    }
    let parts = go_scope::callable_parts(nodes, callable);
    let mut shadows = GoShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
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
            && go_scope::kind_of(nodes, result) == NodeKindLookup::Known(GoNodeKind::ParameterList)
        {
            for item in go_scope::param_decl_names(nodes, result) {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, item.name, source), body_start);
            }
        }
    }

    finish_scope_cache(state, callable, shadows.decls, pkg, query_byte)
}

/// Check whether a `for_statement` header (`for_clause` or `range_clause`) shadows `pkg` inside its body.
fn for_statement_shadows(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    operators: &[GoOperator],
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
                GoNodeKind::ForClause | GoNodeKind::RangeClause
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
    if kind == GoNodeKind::ForClause {
        if let NodeSlot::Present(init) =
            schemas::child_by_field(nodes, header, GoField::Initializer)
            && go_scope::kind_of(nodes, init)
                == NodeKindLookup::Known(GoNodeKind::ShortVarDeclaration)
            && lhs_declares(nodes, init, pkg, source) == Flag::Raised
        {
            return Flag::Raised;
        }
    } else if kind == GoNodeKind::RangeClause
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
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    pkg: IdentSlice<'_>,
    source: SourceText<'_>,
) -> Flag {
    let NodeSlot::Present(lhs) = schemas::child_by_field(nodes, node, GoField::Left) else {
        return Flag::Lowered;
    };
    for item in go_scope::short_var_idents(nodes, lhs) {
        if go_scope::text_of(nodes, item, source) == pkg {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
