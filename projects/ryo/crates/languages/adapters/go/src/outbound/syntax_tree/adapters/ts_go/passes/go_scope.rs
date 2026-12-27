//! Shared authoritative Go scope, declaration, callable, and import-identity helpers on flat nodes.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{
    DecodedNodeKind, FlatGoNode, GoNode, IdentSlice, ImportPath, NodeSlot, OpLookup, SourceText,
};
use super::literals;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;
use std::borrow::Cow;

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
        ident_node: GoNode,
    },
}

/// Structural fields of a Go callable (`function_declaration`, `method_declaration`, `func_literal`).
#[derive(Clone, Copy)]
pub(super) struct CallableParts {
    /// Optional method receiver parameter list.
    pub receiver: NodeSlot,
    /// Optional generic type parameter list.
    pub type_parameters: NodeSlot,
    /// Optional value parameter list.
    pub parameters: NodeSlot,
    /// Optional result type or named result parameter list.
    pub result: NodeSlot,
    /// Optional function body block (`Absent` for bodyless declarations).
    pub body: NodeSlot,
}

/// Resolve the concrete [`Node`] kind of `node` inside `nodes` in O(1).
#[inline]
pub(super) fn kind_of(nodes: &[FlatGoNode], node: GoNode) -> DecodedNodeKind {
    nodes
        .get(schemas::u32_to_usize(node.0))
        .map_or(DecodedNodeKind::Unknown, |flat| {
            schemas::decode_node(flat.kind_raw)
        })
}

/// Borrow source text for `node`.
#[inline]
pub(super) fn text_of<'a>(
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'a>,
) -> IdentSlice<'a> {
    nodes
        .get(schemas::u32_to_usize(node.0))
        .map_or(IdentSlice(""), |&flat| {
            IdentSlice(schemas::flat_text(flat, source))
        })
}

/// Whether `range_clause` or `receive_statement` uses `:=` rather than `=`.
#[inline]
pub(super) fn has_define_token(nodes: &[FlatGoNode], node: GoNode) -> Flag {
    if let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0))
        && schemas::decode_op(flat.op_raw) == OpLookup::Present(Token::Define)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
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
    nodes: &[FlatGoNode],
    spec: GoNode,
    source: SourceText<'a>,
) -> ResolvedImport<'a> {
    let NodeSlot::Present(path_node) = schemas::child_by_role(nodes, spec, Role::Path) else {
        return ResolvedImport::None;
    };
    let DecodedNodeKind::Known(path_kind) = kind_of(nodes, path_node) else {
        return ResolvedImport::None;
    };
    let Ok(path_str) = literals::decode_go_string_cow(path_kind, text_of(nodes, path_node, source))
    else {
        return ResolvedImport::None;
    };
    let (local_name, ident_node) = if let NodeSlot::Present(name_node) =
        schemas::child_by_role(nodes, spec, Role::Name)
    {
        let DecodedNodeKind::Known(name_kind) = kind_of(nodes, name_node) else {
            return ResolvedImport::None;
        };
        if matches!(name_kind, Node::BlankIdentifier | Node::Dot) {
            return ResolvedImport::None;
        }
        (
            Cow::Borrowed(text_of(nodes, name_node, source).0),
            name_node,
        )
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

/// Visit every direct child of `owner` in preorder index order.
#[inline]
pub(super) fn for_each_child(
    nodes: &[FlatGoNode],
    owner: GoNode,
    mut visit: impl FnMut(GoNode, FlatGoNode),
) {
    let Some(&pflat) = nodes.get(schemas::u32_to_usize(owner.0)) else {
        return;
    };
    let mut idx = owner.0.saturating_add(1_u32);
    while idx < pflat.subtree_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
            break;
        };
        visit(GoNode(idx), cflat);
        idx = cflat.subtree_end;
    }
}

/// Visit every direct child of `owner` whose field matches `role`.
#[inline]
pub(super) fn for_each_child_with_role(
    nodes: &[FlatGoNode],
    owner: GoNode,
    role: Role,
    mut visit: impl FnMut(GoNode),
) {
    let target = schemas::encode_role(role);
    for_each_child(nodes, owner, |child, cflat| {
        if cflat.field_raw == target {
            visit(child);
        }
    });
}

/// Visit every `import_spec` inside an `import_declaration` in source order.
pub(super) fn for_each_import_spec(
    nodes: &[FlatGoNode],
    decl: GoNode,
    mut visit: impl FnMut(GoNode),
) {
    for_each_child(nodes, decl, |child, cflat| {
        match schemas::decode_node(cflat.kind_raw) {
            DecodedNodeKind::Known(Node::ImportSpec) => visit(child),
            DecodedNodeKind::Known(Node::ImportSpecList) => {
                for_each_child(nodes, child, |spec, sflat| {
                    if schemas::decode_node(sflat.kind_raw)
                        == DecodedNodeKind::Known(Node::ImportSpec)
                    {
                        visit(spec);
                    }
                });
            }
            DecodedNodeKind::Known(_) | DecodedNodeKind::Unknown => {}
        }
    });
}

/// Extract the canonical callable signature and body fields of a function, method, or func literal.
#[inline]
pub(super) fn callable_parts(nodes: &[FlatGoNode], node: GoNode) -> CallableParts {
    let mut parts = CallableParts {
        receiver: NodeSlot::Absent,
        type_parameters: NodeSlot::Absent,
        parameters: NodeSlot::Absent,
        result: NodeSlot::Absent,
        body: NodeSlot::Absent,
    };
    let recv_raw = schemas::encode_role(Role::Receiver);
    let tparams_raw = schemas::encode_role(Role::TypeParameters);
    let params_raw = schemas::encode_role(Role::Parameters);
    let res_raw = schemas::encode_role(Role::Result);
    let body_raw = schemas::encode_role(Role::Body);
    for_each_child(nodes, node, |child, cflat| {
        if cflat.field_raw == recv_raw {
            parts.receiver = NodeSlot::Present(child);
        } else if cflat.field_raw == tparams_raw {
            parts.type_parameters = NodeSlot::Present(child);
        } else if cflat.field_raw == params_raw {
            parts.parameters = NodeSlot::Present(child);
        } else if cflat.field_raw == res_raw {
            parts.result = NodeSlot::Present(child);
        } else if cflat.field_raw == body_raw {
            parts.body = NodeSlot::Present(child);
        } else {
            // Name or unfielded child.
        }
    });
    parts
}

/// Visit every declared parameter identifier `(name_node, param_decl_node)` in a `parameter_list`.
pub(super) fn for_each_param_decl_name(
    nodes: &[FlatGoNode],
    list: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, list, |param, pflat| {
        if matches!(
            schemas::decode_node(pflat.kind_raw),
            DecodedNodeKind::Known(Node::ParameterDeclaration | Node::VariadicParameterDeclaration)
        ) {
            for_each_child_with_role(nodes, param, Role::Name, |name| visit(name, param));
        }
    });
}

/// Visit every declared type parameter identifier `(name_node, type_param_decl)` in a `type_parameter_list`.
pub(super) fn for_each_type_param_name(
    nodes: &[FlatGoNode],
    list: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, list, |decl, dflat| {
        if schemas::decode_node(dflat.kind_raw)
            == DecodedNodeKind::Known(Node::TypeParameterDeclaration)
        {
            for_each_child_with_role(nodes, decl, Role::Name, |name| visit(name, decl));
        }
    });
}

/// Visit every `name` identifier child of a `var_spec` or `const_spec` in source order.
pub(super) fn for_each_value_spec_name(
    nodes: &[FlatGoNode],
    spec: GoNode,
    visit: impl FnMut(GoNode),
) {
    for_each_child_with_role(nodes, spec, Role::Name, visit);
}

/// Visit every `(name_node, spec_node)` inside a `var_declaration` or `const_declaration`.
pub(super) fn for_each_decl_value_spec_name(
    nodes: &[FlatGoNode],
    decl: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, decl, |child, cflat| {
        match schemas::decode_node(cflat.kind_raw) {
            DecodedNodeKind::Known(Node::VarSpec | Node::ConstSpec) => {
                for_each_child_with_role(nodes, child, Role::Name, |name| visit(name, child));
            }
            DecodedNodeKind::Known(Node::VarSpecList) => {
                for_each_child(nodes, child, |spec, sflat| {
                    if matches!(
                        schemas::decode_node(sflat.kind_raw),
                        DecodedNodeKind::Known(Node::VarSpec | Node::ConstSpec)
                    ) {
                        for_each_child_with_role(nodes, spec, Role::Name, |name| visit(name, spec));
                    }
                });
            }
            DecodedNodeKind::Known(_) | DecodedNodeKind::Unknown => {}
        }
    });
}

/// Visit every `(name_node, spec_node)` inside a `type_declaration`.
pub(super) fn for_each_type_spec(
    nodes: &[FlatGoNode],
    decl: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, decl, |child, cflat| {
        if matches!(
            schemas::decode_node(cflat.kind_raw),
            DecodedNodeKind::Known(Node::TypeSpec | Node::TypeAlias)
        ) && let NodeSlot::Present(name) = schemas::child_by_role(nodes, child, Role::Name)
        {
            visit(name, child);
        }
    });
}

/// Visit every `identifier` node on the LHS `expression_list` of a short variable declaration.
pub(super) fn for_each_short_var_ident(
    nodes: &[FlatGoNode],
    lhs: GoNode,
    mut visit: impl FnMut(GoNode),
) {
    for_each_child(nodes, lhs, |item, iflat| {
        if schemas::decode_node(iflat.kind_raw) == DecodedNodeKind::Known(Node::Identifier) {
            visit(item);
        }
    });
}

#[cfg(test)]
#[path = "go_scope_test.rs"]
mod tests;
