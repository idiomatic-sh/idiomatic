//! Lazy scope-aware Go `SyntaxProperty::QualifiedName` resolution pass.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    GoGrammarTables, IdentSlice, ImportPath, MappedNode, QualifiedParts, QualifiedQuery,
    QualifiedState, ScopeShadows, SourceText, TsChild,
};
use super::go_scope::{self, ResolvedImport};
use crate::domain::nodes::types::Node;
use core::cell::RefCell;
use rustc_hash::FxHashMap;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use std::borrow::Cow;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Stack buffer size for zero-allocation `<pkg_path>.<member>` formatting.
const STACK_QUAL_CAP: usize = 256_usize;

/// Retained capacity ceiling for the reusable ancestor-path scratch buffer.
const ANCESTOR_SCRATCH_CAP: usize = 64_usize;

/// Extract direct `(pkg, member)` slices from a `selector_expression` or `qualified_type` in O(1).
#[inline]
pub(in super::super) fn extract_parts<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
) -> QualifiedParts<'a> {
    match go_scope::kind_of(node, tables) {
        MappedNode::Known(Node::SelectorExpression) => {
            if let TsChild::Present(operand) = schemas::child_of(node, tables.fields.operand)
                && go_scope::kind_of(operand, tables) == MappedNode::Known(Node::Identifier)
                && let TsChild::Present(field) = schemas::child_of(node, tables.fields.field)
            {
                QualifiedParts::Parts {
                    pkg: go_scope::text_of(operand, source),
                    member: go_scope::text_of(field, source),
                }
            } else {
                QualifiedParts::Inapplicable
            }
        }
        MappedNode::Known(Node::QualifiedType) => {
            if let TsChild::Present(pkg) = schemas::child_of(node, tables.fields.package)
                && let TsChild::Present(name) = schemas::child_of(node, tables.fields.name)
            {
                QualifiedParts::Parts {
                    pkg: go_scope::text_of(pkg, source),
                    member: go_scope::text_of(name, source),
                }
            } else {
                QualifiedParts::Inapplicable
            }
        }
        MappedNode::Known(_) | MappedNode::NotNode => QualifiedParts::Inapplicable,
    }
}

/// Collect top-level file imports (minus package-level shadowing decls) without walking function bodies.
pub(in super::super) fn collect_file_imports<'a>(
    root: TsNode<'a>,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
) -> QualifiedState<'a> {
    let mut imports = FxHashMap::default();
    let mut file_decls = Vec::new();
    collect_file_imports_and_decls(root, source, tables, &mut imports, &mut file_decls);
    if !imports.is_empty() {
        for decl_name in file_decls {
            drop(imports.remove(decl_name.0));
        }
    }
    QualifiedState {
        imports,
        scope_shadows: RefCell::new(FxHashMap::default()),
        ancestors_scratch: RefCell::new(Vec::new()),
        #[cfg(test)]
        scanned_items: core::cell::Cell::new(0_usize),
    }
}

/// Resolve an import-qualified name for one node and pass its UTF-8 bytes directly to `inspect`.
#[inline]
pub(in super::super) fn with_qualified_bytes<'a, R>(
    state: &QualifiedState<'a>,
    query: QualifiedQuery<'a>,
    cursor: &mut TreeCursor<'a>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(import_path) = state.imports.get(query.pkg.0) else {
        return FactBytesMatch::Absent;
    };
    if is_shadowed(state, query, cursor) == Flag::Raised {
        return FactBytesMatch::Absent;
    }
    let pkg_bytes = import_path.0.as_bytes();
    let mem_bytes = query.member.0.as_bytes();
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
        let slice = buf.get(..total).unwrap_or_default();
        return FactBytesMatch::Found(inspect(slice));
    }
    let mut buf = Vec::with_capacity(total);
    buf.extend_from_slice(pkg_bytes);
    buf.push(b'.');
    buf.extend_from_slice(mem_bytes);
    FactBytesMatch::Found(inspect(&buf))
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

/// Record that local `name` becomes visible at `visible_at` if it matches a file import.
#[inline]
fn record_shadow<'a>(
    imports: &FxHashMap<Cow<'a, str>, ImportPath<'a>>,
    decls: &mut FxHashMap<&'a str, usize>,
    name: &'a str,
    visible_at: usize,
) {
    if name == BLANK_IDENT || !imports.contains_key(name) {
        return;
    }
    if let Some(existing) = decls.get_mut(name) {
        if visible_at < *existing {
            *existing = visible_at;
        }
    } else {
        decls.extend([(name, visible_at)]);
    }
}

/// Check whether `pkg` is shadowed at `query_byte` in a cached [`ScopeShadows`] entry in O(1).
#[inline]
fn shadows_at(entry: &ScopeShadows<'_>, pkg: &str, query_byte: usize) -> Flag {
    match entry {
        ScopeShadows::Clean => Flag::Lowered,
        ScopeShadows::EarliestByName(by_name) => match by_name.get(pkg) {
            Some(&visible_at) if visible_at <= query_byte => Flag::Raised,
            Some(_) | None => Flag::Lowered,
        },
    }
}

/// Cache `decls` under `scope_id` and return whether `pkg` is already visible at `query_byte`.
fn finish_scope_cache<'a>(
    state: &QualifiedState<'a>,
    scope_id: usize,
    decls: FxHashMap<&'a str, usize>,
    pkg: &str,
    query_byte: usize,
) -> Flag {
    let entry = if decls.is_empty() {
        ScopeShadows::Clean
    } else {
        ScopeShadows::EarliestByName(decls)
    };
    let hit = shadows_at(&entry, pkg, query_byte);
    state.scope_shadows.borrow_mut().extend([(scope_id, entry)]);
    hit
}

/// Collect the AST path from `root` down to `target` (inclusive) in one O(depth) cursor descent.
fn collect_ancestor_path<'a>(
    root: TsNode<'a>,
    target: TsNode<'a>,
    cursor: &mut TreeCursor<'a>,
    path: &mut Vec<TsNode<'a>>,
) {
    path.clear();
    if path.capacity() > ANCESTOR_SCRATCH_CAP {
        path.shrink_to(ANCESTOR_SCRATCH_CAP);
    }
    let target_id = target.id();
    let target_start = target.start_byte();
    let target_end = target.end_byte();
    cursor.reset(root);
    loop {
        let curr = cursor.node();
        if curr.start_byte() <= target_start && target_end <= curr.end_byte() {
            path.push(curr);
            if curr.id() == target_id {
                break;
            }
            if cursor.goto_first_child_for_byte(target_start).is_none() {
                break;
            }
        } else if curr.start_byte() <= target_start {
            if !cursor.goto_next_sibling() {
                break;
            }
        } else {
            break;
        }
    }
}

/// Check whether `query.pkg` is shadowed at `query.node` by walking only its lexical ancestor chain.
fn is_shadowed<'a>(
    state: &QualifiedState<'a>,
    query: QualifiedQuery<'a>,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let pkg = query.pkg.0;
    let query_byte = query.node.start_byte();
    let source = query.source;
    let tables = query.tables;
    let mut path = state.ancestors_scratch.borrow_mut();
    collect_ancestor_path(query.root, query.node, cursor, &mut path);

    for pair in path.windows(2_usize).skip(1_usize).rev() {
        let [parent, child] = *pair else {
            continue;
        };
        let MappedNode::Known(kind) = go_scope::kind_of(parent, tables) else {
            continue;
        };
        if kind == Node::StatementList {
            if statement_list_shadows(state, parent, query_byte, pkg, source, tables, cursor)
                == Flag::Raised
            {
                return Flag::Raised;
            }
        } else if matches!(
            kind,
            Node::FunctionDeclaration | Node::MethodDeclaration | Node::FuncLiteral
        ) {
            if callable_shadows(state, parent, query_byte, pkg, source, tables, cursor)
                == Flag::Raised
            {
                return Flag::Raised;
            }
        } else if matches!(kind, Node::VarSpecList | Node::ConstDeclaration) {
            if spec_list_shadows(state, parent, query_byte, pkg, source, tables, cursor)
                == Flag::Raised
            {
                return Flag::Raised;
            }
        } else if kind == Node::TypeDeclaration {
            if type_decl_shadows(state, parent, query_byte, pkg, source, tables, cursor)
                == Flag::Raised
            {
                return Flag::Raised;
            }
        } else if matches!(
            kind,
            Node::IfStatement | Node::ExpressionSwitchStatement | Node::TypeSwitchStatement
        ) {
            if let TsChild::Present(init) = schemas::child_of(parent, tables.fields.initializer)
                && child.id() != init.id()
                && short_var_declares(init, pkg, source, tables, cursor) == Flag::Raised
            {
                return Flag::Raised;
            }
            if kind == Node::TypeSwitchStatement
                && matches!(
                    go_scope::kind_of(child, tables),
                    MappedNode::Known(Node::TypeCase | Node::DefaultCase)
                )
                && let TsChild::Present(alias) = schemas::child_of(parent, tables.fields.alias)
                && go_scope::text_of(alias, source).0 == pkg
            {
                return Flag::Raised;
            }
        } else if kind == Node::ForStatement {
            if for_statement_shadows(parent, child, pkg, source, tables, cursor) == Flag::Raised {
                return Flag::Raised;
            }
        } else if kind == Node::ForClause {
            if let TsChild::Present(init) = schemas::child_of(parent, tables.fields.initializer)
                && child.id() != init.id()
                && short_var_declares(init, pkg, source, tables, cursor) == Flag::Raised
            {
                return Flag::Raised;
            }
        } else if kind == Node::CommunicationCase {
            if let TsChild::Present(comm) = schemas::child_of(parent, tables.fields.communication)
                && child.id() != comm.id()
                && go_scope::kind_of(comm, tables) == MappedNode::Known(Node::ReceiveStatement)
                && go_scope::has_define_token(comm, tables, cursor) == Flag::Raised
                && lhs_declares(comm, pkg, source, tables, cursor) == Flag::Raised
            {
                return Flag::Raised;
            }
        } else {
            // Other ancestor kinds cannot introduce local bindings visible at `child`.
        }
    }
    Flag::Lowered
}

/// Check cached O(1) direct import-shadowing declarations in `stmt_list` visible at `query_byte`.
fn statement_list_shadows<'a>(
    state: &QualifiedState<'a>,
    stmt_list: TsNode<'a>,
    query_byte: usize,
    pkg: &str,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let list_id = stmt_list.id();
    if let Some(cached) = state.scope_shadows.borrow().get(&list_id) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut decls = FxHashMap::default();
    let comment_id = tables.comment_kind_id.0;
    let mut stmts = Vec::new();
    cursor.reset(stmt_list);
    if cursor.goto_first_child() {
        loop {
            let stmt = cursor.node();
            if stmt.is_named() && stmt.kind_id() != comment_id {
                stmts.push(stmt);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    for stmt in stmts {
        count_scanned_item(state);
        collect_direct_stmt_shadows(stmt, &state.imports, source, tables, cursor, &mut decls);
    }
    finish_scope_cache(state, list_id, decls, pkg, query_byte)
}

/// Record direct binding names declared by `stmt` that match an imported package name.
fn collect_direct_stmt_shadows<'a>(
    stmt: TsNode<'a>,
    imports: &FxHashMap<Cow<'a, str>, ImportPath<'a>>,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    decls: &mut FxHashMap<&'a str, usize>,
) {
    let MappedNode::Known(kind) = go_scope::kind_of(stmt, tables) else {
        return;
    };
    let end_byte = stmt.end_byte();
    if kind == Node::ShortVarDeclaration {
        if let TsChild::Present(lhs) = schemas::child_of(stmt, tables.fields.left) {
            go_scope::for_each_short_var_ident(lhs, tables, cursor, |item| {
                record_shadow(imports, decls, go_scope::text_of(item, source).0, end_byte);
            });
        }
    } else if matches!(kind, Node::VarDeclaration | Node::ConstDeclaration) {
        go_scope::for_each_decl_value_spec_name(stmt, tables, cursor, |name_node, _| {
            record_shadow(
                imports,
                decls,
                go_scope::text_of(name_node, source).0,
                end_byte,
            );
        });
    } else if kind == Node::TypeDeclaration {
        go_scope::for_each_type_spec(stmt, tables, cursor, |name_node, spec_node| {
            record_shadow(
                imports,
                decls,
                go_scope::text_of(name_node, source).0,
                spec_node.start_byte(),
            );
        });
    } else {
        // Non-declaration statements do not introduce block-level bindings.
    }
}

/// Check cached O(1) declaration visibility for grouped `var (...)` / `const (...)` spec lists.
fn spec_list_shadows<'a>(
    state: &QualifiedState<'a>,
    list: TsNode<'a>,
    query_byte: usize,
    pkg: &str,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let list_id = list.id();
    if let Some(cached) = state.scope_shadows.borrow().get(&list_id) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut decls = FxHashMap::default();
    let mut specs = Vec::new();
    cursor.reset(list);
    if cursor.goto_first_child() {
        loop {
            let spec = cursor.node();
            if spec.is_named()
                && matches!(
                    go_scope::kind_of(spec, tables),
                    MappedNode::Known(Node::VarSpec | Node::ConstSpec)
                )
            {
                specs.push(spec);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    for spec in specs {
        count_scanned_item(state);
        let visible_at = spec.end_byte();
        go_scope::for_each_value_spec_name(spec, tables, cursor, |name_node| {
            record_shadow(
                &state.imports,
                &mut decls,
                go_scope::text_of(name_node, source).0,
                visible_at,
            );
        });
    }
    finish_scope_cache(state, list_id, decls, pkg, query_byte)
}

/// Check cached O(1) declaration visibility for grouped local `type (...)` declarations.
fn type_decl_shadows<'a>(
    state: &QualifiedState<'a>,
    decl: TsNode<'a>,
    query_byte: usize,
    pkg: &str,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let decl_id = decl.id();
    if let Some(cached) = state.scope_shadows.borrow().get(&decl_id) {
        return shadows_at(cached, pkg, query_byte);
    }
    let mut decls = FxHashMap::default();
    go_scope::for_each_type_spec(decl, tables, cursor, |name_node, spec_node| {
        count_scanned_item(state);
        record_shadow(
            &state.imports,
            &mut decls,
            go_scope::text_of(name_node, source).0,
            spec_node.start_byte(),
        );
    });
    finish_scope_cache(state, decl_id, decls, pkg, query_byte)
}

/// Check cached O(1) import-shadowing type params and body-scoped receiver/param/result bindings.
fn callable_shadows<'a>(
    state: &QualifiedState<'a>,
    callable: TsNode<'a>,
    query_byte: usize,
    pkg: &str,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let call_id = callable.id();
    if let Some(cached) = state.scope_shadows.borrow().get(&call_id) {
        return shadows_at(cached, pkg, query_byte);
    }
    let parts = go_scope::callable_parts(callable, tables);
    let mut decls = FxHashMap::default();

    // Generic type parameters are visible across constraints, signature types, and function body.
    if let TsChild::Present(tparams) = parts.type_parameters {
        let visible_at = tparams.start_byte();
        go_scope::for_each_type_param_name(tparams, tables, cursor, |name_node, _| {
            count_scanned_item(state);
            record_shadow(
                &state.imports,
                &mut decls,
                go_scope::text_of(name_node, source).0,
                visible_at,
            );
        });
    }

    // Per Go spec, receiver, parameter, and named result scopes begin at the function body,
    // NOT inside the parameter or result type lists.
    if let TsChild::Present(body) = parts.body {
        let body_start = body.start_byte();
        if let TsChild::Present(recv) = parts.receiver {
            go_scope::for_each_param_decl_name(recv, tables, cursor, |name_node, _| {
                count_scanned_item(state);
                record_shadow(
                    &state.imports,
                    &mut decls,
                    go_scope::text_of(name_node, source).0,
                    body_start,
                );
            });
        }
        if let TsChild::Present(params) = parts.parameters {
            go_scope::for_each_param_decl_name(params, tables, cursor, |name_node, _| {
                count_scanned_item(state);
                record_shadow(
                    &state.imports,
                    &mut decls,
                    go_scope::text_of(name_node, source).0,
                    body_start,
                );
            });
        }
        if let TsChild::Present(result) = parts.result
            && go_scope::kind_of(result, tables) == MappedNode::Known(Node::ParameterList)
        {
            go_scope::for_each_param_decl_name(result, tables, cursor, |name_node, _| {
                count_scanned_item(state);
                record_shadow(
                    &state.imports,
                    &mut decls,
                    go_scope::text_of(name_node, source).0,
                    body_start,
                );
            });
        }
    }

    finish_scope_cache(state, call_id, decls, pkg, query_byte)
}

/// Check whether a `for_statement` header (`for_clause` or `range_clause`) shadows `pkg` inside its body.
fn for_statement_shadows<'a>(
    for_stmt: TsNode<'a>,
    child: TsNode<'a>,
    pkg: &str,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let child_id = child.id();
    let mut header_node = TsChild::Absent;
    cursor.reset(for_stmt);
    if cursor.goto_first_child() {
        loop {
            let header = cursor.node();
            if header.is_named() && header.id() != child_id {
                let mapped = go_scope::kind_of(header, tables);
                if matches!(
                    mapped,
                    MappedNode::Known(Node::ForClause | Node::RangeClause)
                ) {
                    header_node = TsChild::Present(header);
                    break;
                }
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    let TsChild::Present(header) = header_node else {
        return Flag::Lowered;
    };
    let MappedNode::Known(kind) = go_scope::kind_of(header, tables) else {
        return Flag::Lowered;
    };
    if kind == Node::ForClause {
        if let TsChild::Present(init) = schemas::child_of(header, tables.fields.initializer)
            && short_var_declares(init, pkg, source, tables, cursor) == Flag::Raised
        {
            return Flag::Raised;
        }
    } else if kind == Node::RangeClause
        && go_scope::has_define_token(header, tables, cursor) == Flag::Raised
        && lhs_declares(header, pkg, source, tables, cursor) == Flag::Raised
    {
        return Flag::Raised;
    } else {
        // Non-binding clause.
    }
    Flag::Lowered
}

/// Check whether `node` is a `short_var_declaration` whose LHS declares `pkg`.
#[inline]
fn short_var_declares<'a>(
    node: TsNode<'a>,
    pkg: &str,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    if go_scope::kind_of(node, tables) != MappedNode::Known(Node::ShortVarDeclaration) {
        return Flag::Lowered;
    }
    lhs_declares(node, pkg, source, tables, cursor)
}

/// Check whether `node`'s `left` expression list contains an `identifier` equal to `pkg`.
fn lhs_declares<'a>(
    node: TsNode<'a>,
    pkg: &str,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let TsChild::Present(lhs) = schemas::child_of(node, tables.fields.left) else {
        return Flag::Lowered;
    };
    let mut found = Flag::Lowered;
    go_scope::for_each_short_var_ident(lhs, tables, cursor, |item| {
        if go_scope::text_of(item, source).0 == pkg {
            found = Flag::Raised;
        }
    });
    found
}

/// Scan top-level imports and package-scope declarations once before walking function bodies.
fn collect_file_imports_and_decls<'a>(
    root: TsNode<'a>,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
    imports: &mut FxHashMap<Cow<'a, str>, ImportPath<'a>>,
    file_decls: &mut Vec<IdentSlice<'a>>,
) {
    let mut cursor = root.walk();
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if child.is_named()
            && let MappedNode::Known(kind) = go_scope::kind_of(child, tables)
        {
            if kind == Node::ImportDeclaration {
                go_scope::visit_import_specs_at_cursor(tables, &mut cursor, |spec| {
                    if let ResolvedImport::Bound {
                        local_name,
                        import_path,
                        ..
                    } = go_scope::resolve_import_spec(spec, source, tables)
                    {
                        drop(imports.insert(local_name, import_path));
                    }
                });
            } else if kind == Node::FunctionDeclaration {
                if let TsChild::Present(name) = schemas::child_of(child, tables.fields.name) {
                    file_decls.push(go_scope::text_of(name, source));
                }
            } else if matches!(kind, Node::VarDeclaration | Node::ConstDeclaration) {
                go_scope::visit_decl_value_spec_names_at_cursor(
                    tables,
                    &mut cursor,
                    |name_node, _| {
                        let name = go_scope::text_of(name_node, source);
                        if name.0 != BLANK_IDENT {
                            file_decls.push(name);
                        }
                    },
                );
            } else if kind == Node::TypeDeclaration {
                go_scope::visit_type_specs_at_cursor(tables, &mut cursor, |name_node, _| {
                    let ident = go_scope::text_of(name_node, source);
                    if ident.0 != BLANK_IDENT {
                        file_decls.push(ident);
                    }
                });
            } else {
                // Other top-level items do not introduce package-level bindings.
            }
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}
