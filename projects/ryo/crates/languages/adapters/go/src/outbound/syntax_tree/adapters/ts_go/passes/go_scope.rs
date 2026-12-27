//! Shared authoritative Go scope, declaration, callable, and import-identity helpers.
//!
//! Consumed by both [`super::qualified`] and [`super::bindings`] so import names,
//! parameter visibility, and declaration enumeration share one single source of truth.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    GoGrammarTables, IdentSlice, ImportPath, MappedNode, MappedTsField, SourceText, TsChild,
};
use super::literals;
use crate::domain::nodes::types::Node;
use core::num::NonZeroU16;
use ryo_language::Flag;
use std::borrow::Cow;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Resolved local package binding identity of one Go `import_spec`.
pub(super) enum ResolvedImport<'a> {
    /// Blank (`_`), dot (`.`), or unresolvable import introducing no local package binding.
    None,
    /// Named or default local package binding with its canonical import path and declaration node.
    Bound {
        /// Local package identifier visible in the file scope (explicit alias or derived default).
        local_name: Cow<'a, str>,
        /// Decoded canonical Go import path (for example `"example.com/foo/v2"`).
        import_path: ImportPath<'a>,
        /// Identifier node representing the declaration site (`name` alias node, else `path` node).
        ident_node: TsNode<'a>,
    },
}

/// Structural fields of a Go callable (`function_declaration`, `method_declaration`, `func_literal`).
#[derive(Clone, Copy)]
pub(super) struct CallableParts<'a> {
    /// Optional method receiver parameter list.
    pub receiver: TsChild<'a>,
    /// Optional generic type parameter list.
    pub type_parameters: TsChild<'a>,
    /// Optional value parameter list.
    pub parameters: TsChild<'a>,
    /// Optional result type or named result parameter list.
    pub result: TsChild<'a>,
    /// Optional function body block (`None` for bodyless declarations).
    pub body: TsChild<'a>,
}

/// Resolve the concrete `Node` kind of `node` in O(1).
#[inline]
pub(super) fn kind_of(node: TsNode<'_>, tables: &GoGrammarTables) -> MappedNode {
    match tables.node_by_id.get(usize::from(node.kind_id())) {
        Some(&mapped) => mapped,
        None => MappedNode::NotNode,
    }
}

/// Borrow source text for `node`.
#[inline]
pub(super) fn text_of<'a>(node: TsNode<'_>, source: SourceText<'a>) -> IdentSlice<'a> {
    IdentSlice(
        source
            .0
            .get(node.start_byte()..node.end_byte())
            .unwrap_or_default(),
    )
}

/// Whether `range_clause` or `receive_statement` uses `:=` rather than `=`.
#[inline]
pub(super) fn has_define_token<'a>(
    node: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> Flag {
    let define_id = tables.define_kind_id.0;
    cursor.reset(node);
    if cursor.goto_first_child() {
        loop {
            if cursor.node().kind_id() == define_id {
                return Flag::Raised;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Flag::Lowered
}

/// Whether `segment` is a Go module semantic major-version suffix (`vN` with `N >= 2`, no leading zero).
pub(super) fn is_major_version_segment(segment: IdentSlice<'_>) -> Flag {
    let Some(digits) = segment.0.strip_prefix('v') else {
        return Flag::Lowered;
    };
    let bytes = digits.as_bytes();
    let Some(&first) = bytes.first() else {
        return Flag::Lowered;
    };
    if !bytes.iter().all(u8::is_ascii_digit) {
        return Flag::Lowered;
    }
    let valid = if bytes.len() == 1_usize {
        matches!(first, b'2'..=b'9')
    } else {
        matches!(first, b'1'..=b'9')
    };
    if valid { Flag::Raised } else { Flag::Lowered }
}

/// Derive the default local package identifier from a Go import path, stripping trailing `/vN` (`N >= 2`).
pub(super) fn default_import_name(import_path: IdentSlice<'_>) -> IdentSlice<'_> {
    let trimmed = import_path.0.trim_end_matches('/');
    let last = trimmed.rsplit('/').next().unwrap_or(trimmed);
    if is_major_version_segment(IdentSlice(last)) == Flag::Raised
        && let Some((head, _)) = trimmed.rsplit_once('/')
        && !head.is_empty()
    {
        return IdentSlice(head.rsplit('/').next().unwrap_or(head));
    }
    IdentSlice(last)
}

/// Resolve the local package name, canonical import path, and declaration node of one `import_spec`.
pub(super) fn resolve_import_spec<'a>(
    spec: TsNode<'a>,
    source: SourceText<'a>,
    tables: &GoGrammarTables,
) -> ResolvedImport<'a> {
    let TsChild::Present(path_node) = schemas::child_of(spec, tables.fields.path) else {
        return ResolvedImport::None;
    };
    let MappedNode::Known(path_kind) = kind_of(path_node, tables) else {
        return ResolvedImport::None;
    };
    let Ok(path_str) = literals::decode_go_string_cow(path_kind, text_of(path_node, source)) else {
        return ResolvedImport::None;
    };
    let (local_name, ident_node) = if let TsChild::Present(name_node) =
        schemas::child_of(spec, tables.fields.name)
    {
        let MappedNode::Known(name_kind) = kind_of(name_node, tables) else {
            return ResolvedImport::None;
        };
        if matches!(name_kind, Node::BlankIdentifier | Node::Dot) {
            return ResolvedImport::None;
        }
        (Cow::Borrowed(text_of(name_node, source).0), name_node)
    } else {
        let derived = match &path_str {
            Cow::Borrowed(borrowed) => Cow::Borrowed(default_import_name(IdentSlice(borrowed)).0),
            Cow::Owned(owned) => {
                Cow::Owned(default_import_name(IdentSlice(owned.as_str())).0.to_owned())
            }
        };
        (derived, path_node)
    };
    if local_name.is_empty() || local_name.as_ref() == BLANK_IDENT {
        return ResolvedImport::None;
    }
    ResolvedImport::Bound {
        local_name,
        import_path: ImportPath(path_str),
        ident_node,
    }
}

/// Visit every `import_spec` inside the cursor's current `import_spec_list` in source order.
fn visit_import_specs_in_list_at_cursor<'a>(
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    visit: &mut impl FnMut(TsNode<'a>),
) {
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let spec = cursor.node();
        if spec.is_named() && kind_of(spec, tables) == MappedNode::Known(Node::ImportSpec) {
            visit(spec);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let moved_up = cursor.goto_parent();
    debug_assert!(moved_up, "import spec list child must return to list");
}

/// Visit every `import_spec` inside the cursor's current `import_declaration` in source order.
pub(super) fn visit_import_specs_at_cursor<'a>(
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>),
) {
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if child.is_named() {
            match kind_of(child, tables) {
                MappedNode::Known(Node::ImportSpec) => visit(child),
                MappedNode::Known(Node::ImportSpecList) => {
                    visit_import_specs_in_list_at_cursor(tables, cursor, &mut visit);
                }
                MappedNode::Known(_) | MappedNode::NotNode => {}
            }
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let moved_up = cursor.goto_parent();
    debug_assert!(moved_up, "import declaration child must return to decl");
}

/// Extract the canonical callable signature and body fields of a function, method, or func literal.
#[inline]
pub(super) fn callable_parts<'a>(node: TsNode<'a>, tables: &GoGrammarTables) -> CallableParts<'a> {
    CallableParts {
        receiver: schemas::child_of(node, tables.fields.receiver),
        type_parameters: schemas::child_of(node, tables.fields.type_parameters),
        parameters: schemas::child_of(node, tables.fields.parameters),
        result: schemas::child_of(node, tables.fields.result),
        body: schemas::child_of(node, tables.fields.body),
    }
}

/// Visit every direct child of the cursor's current node matching `field_id`, returning the cursor to `owner`.
fn visit_children_with_field_at_cursor<'a>(
    owner: TsNode<'a>,
    field_id: NonZeroU16,
    cursor: &mut TreeCursor<'a>,
    visit: &mut impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        if cursor.field_id() == Some(field_id) {
            visit(cursor.node(), owner);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let moved_up = cursor.goto_parent();
    debug_assert!(moved_up, "field child must return to owner node");
}

/// Visit every declared parameter identifier `(name_node, param_decl_node)` in a `parameter_list`.
pub(super) fn for_each_param_decl_name<'a>(
    list: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    let MappedTsField::Present(name_fid) = tables.fields.name else {
        return;
    };
    cursor.reset(list);
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let param = cursor.node();
        if param.is_named()
            && matches!(
                kind_of(param, tables),
                MappedNode::Known(Node::ParameterDeclaration | Node::VariadicParameterDeclaration)
            )
        {
            visit_children_with_field_at_cursor(param, name_fid, cursor, &mut visit);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Visit every declared type parameter identifier `(name_node, type_param_decl)` in a `type_parameter_list`.
pub(super) fn for_each_type_param_name<'a>(
    list: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    let MappedTsField::Present(name_fid) = tables.fields.name else {
        return;
    };
    cursor.reset(list);
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if child.is_named()
            && kind_of(child, tables) == MappedNode::Known(Node::TypeParameterDeclaration)
        {
            visit_children_with_field_at_cursor(child, name_fid, cursor, &mut visit);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Visit every `name` identifier child of a `var_spec` or `const_spec` in source order.
pub(super) fn for_each_value_spec_name<'a>(
    spec: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>),
) {
    let MappedTsField::Present(name_fid) = tables.fields.name else {
        return;
    };
    cursor.reset(spec);
    if cursor.goto_first_child() {
        loop {
            if cursor.field_id() == Some(name_fid) {
                visit(cursor.node());
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Visit every `(name_node, spec_node)` inside the cursor's current `var_spec_list` in source order.
fn visit_value_spec_names_in_list_at_cursor<'a>(
    tables: &GoGrammarTables,
    name_fid: NonZeroU16,
    cursor: &mut TreeCursor<'a>,
    visit: &mut impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let spec = cursor.node();
        if spec.is_named()
            && matches!(
                kind_of(spec, tables),
                MappedNode::Known(Node::VarSpec | Node::ConstSpec)
            )
        {
            visit_children_with_field_at_cursor(spec, name_fid, cursor, visit);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let moved_up = cursor.goto_parent();
    debug_assert!(moved_up, "var spec list child must return to list");
}

/// Visit every `(name_node, spec_node)` inside the cursor's current `var_declaration` or `const_declaration`.
pub(super) fn visit_decl_value_spec_names_at_cursor<'a>(
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    let MappedTsField::Present(name_fid) = tables.fields.name else {
        return;
    };
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if child.is_named() {
            match kind_of(child, tables) {
                MappedNode::Known(Node::VarSpec | Node::ConstSpec) => {
                    visit_children_with_field_at_cursor(child, name_fid, cursor, &mut visit);
                }
                MappedNode::Known(Node::VarSpecList) => {
                    visit_value_spec_names_in_list_at_cursor(tables, name_fid, cursor, &mut visit);
                }
                MappedNode::Known(_) | MappedNode::NotNode => {}
            }
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let moved_up = cursor.goto_parent();
    debug_assert!(moved_up, "value declaration child must return to decl");
}

/// Visit every `(name_node, spec_node)` inside `decl` (`var_declaration` or `const_declaration`) reusing `cursor`.
pub(super) fn for_each_decl_value_spec_name<'a>(
    decl: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    visit: impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    cursor.reset(decl);
    visit_decl_value_spec_names_at_cursor(tables, cursor, visit);
}

/// Visit every `(name_node, spec_node)` inside the cursor's current `type_declaration` in source order.
pub(super) fn visit_type_specs_at_cursor<'a>(
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if child.is_named()
            && matches!(
                kind_of(child, tables),
                MappedNode::Known(Node::TypeSpec | Node::TypeAlias)
            )
            && let TsChild::Present(name) = schemas::child_of(child, tables.fields.name)
        {
            visit(name, child);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    let moved_up = cursor.goto_parent();
    debug_assert!(moved_up, "type declaration child must return to decl");
}

/// Visit every `(name_node, spec_node)` inside a `type_declaration` reusing `cursor`.
pub(super) fn for_each_type_spec<'a>(
    decl: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    visit: impl FnMut(TsNode<'a>, TsNode<'a>),
) {
    cursor.reset(decl);
    visit_type_specs_at_cursor(tables, cursor, visit);
}

/// Visit every `identifier` node on the LHS `expression_list` of a short variable declaration.
pub(super) fn for_each_short_var_ident<'a>(
    lhs: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
    mut visit: impl FnMut(TsNode<'a>),
) {
    cursor.reset(lhs);
    if cursor.goto_first_child() {
        loop {
            let item = cursor.node();
            if item.is_named() && kind_of(item, tables) == MappedNode::Known(Node::Identifier) {
                visit(item);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Return the first named child of `node` that is not a Go `comment` node, reusing `cursor` when needed.
#[inline]
pub(super) fn first_non_comment_named_child_with_cursor<'a>(
    node: TsNode<'a>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'a>,
) -> TsChild<'a> {
    let comment_id = tables.comment_kind_id.0;
    let Some(first) = node.named_child(0_u32) else {
        return TsChild::Absent;
    };
    if first.kind_id() != comment_id {
        return TsChild::Present(first);
    }
    cursor.reset(node);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named() && child.kind_id() != comment_id {
                return TsChild::Present(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    TsChild::Absent
}

/// Return the first named child of `node` that is not a Go `comment` node without clobbering an active cursor.
#[inline]
pub(super) fn first_non_comment_named_child<'a>(
    node: TsNode<'a>,
    tables: &GoGrammarTables,
) -> TsChild<'a> {
    let comment_id = tables.comment_kind_id.0;
    let Some(first) = node.named_child(0_u32) else {
        return TsChild::Absent;
    };
    if first.kind_id() != comment_id {
        return TsChild::Present(first);
    }
    let mut local_cursor = node.walk();
    if local_cursor.goto_first_child() {
        loop {
            let child = local_cursor.node();
            if child.is_named() && child.kind_id() != comment_id {
                return TsChild::Present(child);
            }
            if !local_cursor.goto_next_sibling() {
                break;
            }
        }
    }
    TsChild::Absent
}

#[cfg(test)]
#[path = "go_scope_test.rs"]
mod tests;
