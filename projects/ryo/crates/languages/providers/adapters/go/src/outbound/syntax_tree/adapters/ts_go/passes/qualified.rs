//! Lazy O(depth) Go import qualification (`pkg.Sym` -> `"import/path.Sym"`) over `&[GoFlatNode]`.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    GoFlatNode, GoNode, ImportPath, NodeSlot, QualifiedParts, QualifiedQuery, QualifiedState,
    ScopeShadows, SourceText,
};
use super::go_scope::{self, NodeKindLookup, ResolvedImport};
use core::cell::RefCell;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_parser_go::{GoField, GoNodeKind, GoOperator};
use std::borrow::Cow;

/// Extract `(pkg, member)` slices from a Go `selector_expression` or `qualified_type` node.
#[inline]
pub(in super::super) fn extract_parts<'a>(
    nodes: &[GoFlatNode],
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

/// Collect top-level file imports (minus package-level shadowing decls) without walking function bodies.
pub(in super::super) fn collect_file_imports<'a>(
    nodes: &[GoFlatNode],
    source: SourceText<'a>,
) -> QualifiedState<'a> {
    let mut imports = FxHashMap::with_hasher(FxBuildHasher);
    let mut file_decls = Vec::new();
    go_scope::for_each_child(nodes, GoNode(0_u32), |child, cflat| {
        let kind = cflat.kind();
        if kind == GoNodeKind::ImportDeclaration {
            go_scope::for_each_import_spec(nodes, child, |spec| {
                if let ResolvedImport::Bound {
                    local_name,
                    import_path,
                    ..
                } = go_scope::resolve_import_spec(nodes, spec, source)
                {
                    drop(imports.insert(local_name, import_path));
                }
            });
        } else if kind == GoNodeKind::FunctionDeclaration {
            if let NodeSlot::Present(name) = schemas::child_by_field(nodes, child, GoField::Name) {
                file_decls.push(go_scope::text_of(nodes, name, source));
            }
        } else if matches!(
            kind,
            GoNodeKind::VarDeclaration | GoNodeKind::ConstDeclaration
        ) {
            go_scope::for_each_decl_value_spec_name(nodes, child, |name_node, _| {
                let name = go_scope::text_of(nodes, name_node, source);
                if name.0 != BLANK_IDENT {
                    file_decls.push(name);
                }
            });
        } else if kind == GoNodeKind::TypeDeclaration {
            go_scope::for_each_type_spec(nodes, child, |name_node, _| {
                let ident = go_scope::text_of(nodes, name_node, source);
                if ident.0 != BLANK_IDENT {
                    file_decls.push(ident);
                }
            });
        } else {
            // Other top-level items do not introduce package-level bindings.
        }
    });
    if !imports.is_empty() {
        for decl_name in file_decls {
            drop(imports.remove(decl_name.0));
        }
    }
    QualifiedState {
        imports,
        scope_shadows: RefCell::new(FxHashMap::with_hasher(FxBuildHasher)),
        #[cfg(test)]
        scanned_items: core::cell::Cell::new(0_usize),
    }
}

/// Stack scratch capacity for `"import/path.Member"` assembly before heap fallback.
const STACK_QUAL_CAP: usize = 256_usize;

/// Format `"import_path.member"` into a stack buffer (or heap fallback) and invoke `inspect`.
#[inline]
fn emit_qualified_bytes<R>(
    import_path: &ImportPath<'_>,
    member: &str,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let pkg_bytes = import_path.0.as_bytes();
    let mem_bytes = member.as_bytes();
    let total = pkg_bytes.len() + 1_usize + mem_bytes.len();
    if total <= STACK_QUAL_CAP {
        let mut buf = [0_u8; STACK_QUAL_CAP];
        if let Some(head) = buf.get_mut(..pkg_bytes.len()) {
            head.copy_from_slice(pkg_bytes);
        }
        if let Some(dot) = buf.get_mut(pkg_bytes.len()) {
            *dot = b'.';
        }
        if let Some(tail) = buf.get_mut(pkg_bytes.len() + 1_usize..total) {
            tail.copy_from_slice(mem_bytes);
        }
        if let Some(slice) = buf.get(..total) {
            return FactBytesMatch::Found(inspect(slice));
        }
        return FactBytesMatch::Absent;
    }
    let mut buf = Vec::with_capacity(total);
    buf.extend_from_slice(pkg_bytes);
    buf.push(b'.');
    buf.extend_from_slice(mem_bytes);
    FactBytesMatch::Found(inspect(&buf))
}

/// Resolve an import-qualified name for one node and pass its UTF-8 bytes directly to `inspect`.
#[inline]
pub(in super::super) fn with_qualified_bytes<'a, R>(
    state: &QualifiedState<'a>,
    query: QualifiedQuery<'a>,
    inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(import_path) = state.imports.get(query.pkg.0) else {
        return FactBytesMatch::Absent;
    };
    let nodes = query.nodes;
    let parents = query.parents;
    let operators = query.operators;
    let pkg = query.pkg.0;
    let Some(&qflat) = nodes.get(schemas::u32_to_usize(query.node.0)) else {
        return emit_qualified_bytes(import_path, query.member.0, inspect);
    };
    let query_byte = u32::from(qflat.start());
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
            return FactBytesMatch::Absent;
        }
        child = parent;
    }
    emit_qualified_bytes(import_path, query.member.0, inspect)
}

/// Increment the test-only scanned-item counter when indexing a scope node.
#[inline]
fn count_scanned_item(state: &QualifiedState<'_>) {
    #[cfg(test)]
    state
        .scanned_items
        .set(state.scanned_items.get().saturating_add(1_usize));
    let QualifiedState { .. } = state;
}

/// Start byte offset of `node`, or `0` if out of bounds.
#[inline]
fn node_start_or_zero(nodes: &[GoFlatNode], node: GoNode) -> u32 {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => u32::from(flat.start()),
        None => 0_u32,
    }
}

/// Per-scope earliest-declaration collector mapping imported names to earliest visibility byte.
struct ShadowMap<'a, 's> {
    /// File-level imported package names.
    imports: &'s FxHashMap<Cow<'a, str>, ImportPath<'a>>,
    /// Earliest byte offset at which each shadowed package name becomes visible in this scope.
    decls: FxHashMap<&'a str, u32>,
}

impl<'a> ShadowMap<'a, '_> {
    /// Record that local `name` becomes visible at `visible_at` if it matches a file import.
    #[inline]
    fn record(&mut self, name: &'a str, visible_at: u32) {
        if name == BLANK_IDENT || !self.imports.contains_key(name) {
            return;
        }
        if let Some(existing) = self.decls.get_mut(name) {
            if visible_at < *existing {
                *existing = visible_at;
            }
        } else {
            self.decls.extend([(name, visible_at)]);
        }
    }
}

/// Check whether `pkg` is shadowed at `query_byte` in a cached [`ScopeShadows`] entry in O(1).
#[inline]
fn shadows_at(entry: &ScopeShadows<'_>, pkg: &str, query_byte: u32) -> Flag {
    match entry {
        ScopeShadows::Clean => Flag::Lowered,
        ScopeShadows::EarliestByName(by_name) => match by_name.get(pkg) {
            Some(&visible_at) if visible_at <= query_byte => Flag::Raised,
            Some(_) | None => Flag::Lowered,
        },
    }
}

/// Cache `decls` under `scope_idx` and return whether `pkg` is already visible at `query_byte`.
fn finish_scope_cache<'a>(
    state: &QualifiedState<'a>,
    scope_idx: u32,
    decls: FxHashMap<&'a str, u32>,
    pkg: &str,
    query_byte: u32,
) -> Flag {
    let hit = match decls.get(pkg) {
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
        .extend([(scope_idx, entry)]);
    hit
}

/// Check whether an `if`, `expression_switch`, or `type_switch` header shadows `pkg`.
fn if_or_switch_shadows(
    nodes: &[GoFlatNode],
    parent: GoNode,
    child: GoNode,
    kind: GoNodeKind,
    pkg: &str,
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
        && go_scope::text_of(nodes, alias, source).0 == pkg
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Check cached O(1) direct import-shadowing declarations in `stmt_list` visible at `query_byte`.
fn statement_list_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[GoFlatNode],
    stmt_list: GoNode,
    query_byte: u32,
    pkg: &str,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&stmt_list.0) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut shadows = ShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };
    go_scope::for_each_child(nodes, stmt_list, |stmt, sflat| {
        count_scanned_item(state);
        let kind = sflat.kind();
        let end_byte = u32::from(sflat.end());
        if kind == GoNodeKind::ShortVarDeclaration {
            if let NodeSlot::Present(lhs) = schemas::child_by_field(nodes, stmt, GoField::Left) {
                go_scope::for_each_short_var_ident(nodes, lhs, |item| {
                    shadows.record(go_scope::text_of(nodes, item, source).0, end_byte);
                });
            }
        } else if matches!(
            kind,
            GoNodeKind::VarDeclaration | GoNodeKind::ConstDeclaration
        ) {
            go_scope::for_each_decl_value_spec_name(nodes, stmt, |name_node, _| {
                shadows.record(go_scope::text_of(nodes, name_node, source).0, end_byte);
            });
        } else if kind == GoNodeKind::TypeDeclaration {
            go_scope::for_each_type_spec(nodes, stmt, |name_node, spec_node| {
                let start = node_start_or_zero(nodes, spec_node);
                shadows.record(go_scope::text_of(nodes, name_node, source).0, start);
            });
        } else {
            // Non-declaration statements do not introduce block-level bindings.
        }
    });
    finish_scope_cache(state, stmt_list.0, shadows.decls, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped `var (...)` / `const (...)` spec lists.
fn spec_list_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[GoFlatNode],
    list: GoNode,
    query_byte: u32,
    pkg: &str,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&list.0) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut shadows = ShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };
    go_scope::for_each_child(nodes, list, |spec, sflat| {
        if matches!(sflat.kind(), GoNodeKind::VarSpec | GoNodeKind::ConstSpec) {
            count_scanned_item(state);
            let visible_at = u32::from(sflat.end());
            go_scope::for_each_value_spec_name(nodes, spec, |name_node| {
                shadows.record(go_scope::text_of(nodes, name_node, source).0, visible_at);
            });
        }
    });
    finish_scope_cache(state, list.0, shadows.decls, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped local `type (...)` declarations.
fn type_decl_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[GoFlatNode],
    decl: GoNode,
    query_byte: u32,
    pkg: &str,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&decl.0) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut shadows = ShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };
    go_scope::for_each_type_spec(nodes, decl, |name_node, spec_node| {
        count_scanned_item(state);
        let start = node_start_or_zero(nodes, spec_node);
        shadows.record(go_scope::text_of(nodes, name_node, source).0, start);
    });
    finish_scope_cache(state, decl.0, shadows.decls, pkg, query_byte)
}

/// Check cached O(1) import-shadowing type params and body-scoped receiver/param/result bindings.
fn callable_shadows<'a>(
    state: &QualifiedState<'a>,
    nodes: &[GoFlatNode],
    callable: GoNode,
    query_byte: u32,
    pkg: &str,
    source: SourceText<'a>,
) -> Flag {
    if let Some(cached) = state.scope_shadows.borrow().get(&callable.0) {
        return shadows_at(cached, pkg, query_byte);
    }
    let parts = go_scope::callable_parts(nodes, callable);
    let mut shadows = ShadowMap {
        imports: &state.imports,
        decls: FxHashMap::with_hasher(FxBuildHasher),
    };

    if let NodeSlot::Present(tparams) = parts.type_parameters {
        let visible_at = node_start_or_zero(nodes, tparams);
        go_scope::for_each_type_param_name(nodes, tparams, |name_node, _| {
            count_scanned_item(state);
            shadows.record(go_scope::text_of(nodes, name_node, source).0, visible_at);
        });
    }

    if let NodeSlot::Present(body) = parts.body {
        let body_start = node_start_or_zero(nodes, body);
        if let NodeSlot::Present(recv) = parts.receiver {
            go_scope::for_each_param_decl_name(nodes, recv, |name_node, _| {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, name_node, source).0, body_start);
            });
        }
        if let NodeSlot::Present(params) = parts.parameters {
            go_scope::for_each_param_decl_name(nodes, params, |name_node, _| {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, name_node, source).0, body_start);
            });
        }
        if let NodeSlot::Present(result) = parts.result
            && go_scope::kind_of(nodes, result) == NodeKindLookup::Known(GoNodeKind::ParameterList)
        {
            go_scope::for_each_param_decl_name(nodes, result, |name_node, _| {
                count_scanned_item(state);
                shadows.record(go_scope::text_of(nodes, name_node, source).0, body_start);
            });
        }
    }

    finish_scope_cache(state, callable.0, shadows.decls, pkg, query_byte)
}

/// Check whether a `for_statement` header (`for_clause` or `range_clause`) shadows `pkg` inside its body.
fn for_statement_shadows(
    nodes: &[GoFlatNode],
    operators: &[GoOperator],
    for_stmt: GoNode,
    child: GoNode,
    pkg: &str,
    source: SourceText<'_>,
) -> Flag {
    let mut header_node = NodeSlot::Absent;
    go_scope::for_each_child(nodes, for_stmt, |header, hflat| {
        if header != child
            && matches!(
                hflat.kind(),
                GoNodeKind::ForClause | GoNodeKind::RangeClause
            )
        {
            header_node = NodeSlot::Present(header);
        }
    });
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
fn lhs_declares(nodes: &[GoFlatNode], node: GoNode, pkg: &str, source: SourceText<'_>) -> Flag {
    let NodeSlot::Present(lhs) = schemas::child_by_field(nodes, node, GoField::Left) else {
        return Flag::Lowered;
    };
    let mut found = Flag::Lowered;
    go_scope::for_each_short_var_ident(nodes, lhs, |item| {
        if go_scope::text_of(nodes, item, source).0 == pkg {
            found = Flag::Raised;
        }
    });
    found
}
