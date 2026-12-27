//! Shared authoritative Go scope, declaration, callable, and import-identity helpers on flat nodes.

use super::super::constants::BLANK_IDENT;
use super::super::schemas;
use super::super::types::{GoFlatNode, GoNode, IdentSlice, ImportPath, NodeSlot, SourceText};
use super::literals;
use ryo_language::Flag;
use ryo_parser_go::{GoField, GoNodeKind, GoOperator, GoTokenKind};
use std::borrow::Cow;

/// Outcome of looking up a flat Go node's concrete [`GoNodeKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKindLookup {
    /// Node index was in bounds and carries this [`GoNodeKind`].
    Known(GoNodeKind),
    /// Node index was out of bounds.
    Absent,
}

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

/// Resolve the concrete [`GoNodeKind`] of `node` inside `nodes` in O(1).
#[inline]
pub(super) fn kind_of(nodes: &[GoFlatNode], node: GoNode) -> NodeKindLookup {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => NodeKindLookup::Known(flat.kind()),
        None => NodeKindLookup::Absent,
    }
}

/// Borrow source text for `node`.
#[inline]
pub(super) fn text_of<'a>(
    nodes: &[GoFlatNode],
    node: GoNode,
    source: SourceText<'a>,
) -> IdentSlice<'a> {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => IdentSlice(schemas::flat_text(flat, source)),
        None => IdentSlice(""),
    }
}

/// Whether `range_clause` or `receive_statement` uses `:=` rather than `=`.
#[inline]
pub(super) fn has_define_token(operators: &[GoOperator], node: GoNode) -> Flag {
    if matches!(
        operators.get(schemas::u32_to_usize(node.0)),
        Some(&GoOperator::Token(GoTokenKind::Define))
    ) {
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
    nodes: &[GoFlatNode],
    spec: GoNode,
    source: SourceText<'a>,
) -> ResolvedImport<'a> {
    let NodeSlot::Present(path_node) = schemas::child_by_field(nodes, spec, GoField::Path) else {
        return ResolvedImport::None;
    };
    let NodeKindLookup::Known(path_kind) = kind_of(nodes, path_node) else {
        return ResolvedImport::None;
    };
    let Ok(path_str) = literals::decode_go_string_cow(path_kind, text_of(nodes, path_node, source))
    else {
        return ResolvedImport::None;
    };
    let (local_name, ident_node) = if let NodeSlot::Present(name_node) =
        schemas::child_by_field(nodes, spec, GoField::Name)
    {
        let NodeKindLookup::Known(name_kind) = kind_of(nodes, name_node) else {
            return ResolvedImport::None;
        };
        if matches!(name_kind, GoNodeKind::BlankIdentifier | GoNodeKind::Dot) {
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
    nodes: &[GoFlatNode],
    owner: GoNode,
    mut visit: impl FnMut(GoNode, GoFlatNode),
) {
    let Some(&pflat) = nodes.get(schemas::u32_to_usize(owner.0)) else {
        return;
    };
    let end = u32::from(pflat.subtree_end());
    let mut idx = owner.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(idx)) else {
            break;
        };
        visit(GoNode(idx), cflat);
        idx = u32::from(cflat.subtree_end());
    }
}

/// Visit every direct child of `owner` whose field matches `field`.
#[inline]
pub(super) fn for_each_child_with_field(
    nodes: &[GoFlatNode],
    owner: GoNode,
    field: GoField,
    mut visit: impl FnMut(GoNode),
) {
    for_each_child(nodes, owner, |child, cflat| {
        if cflat.field() == field {
            visit(child);
        }
    });
}

/// Visit every `import_spec` inside an `import_declaration` in source order.
pub(super) fn for_each_import_spec(
    nodes: &[GoFlatNode],
    decl: GoNode,
    mut visit: impl FnMut(GoNode),
) {
    for_each_child(nodes, decl, |child, cflat| {
        if cflat.kind() == GoNodeKind::ImportSpec {
            visit(child);
        } else if cflat.kind() == GoNodeKind::ImportSpecList {
            for_each_child(nodes, child, |spec, sflat| {
                if sflat.kind() == GoNodeKind::ImportSpec {
                    visit(spec);
                }
            });
        } else {
            // Non-spec token or unrelated child.
        }
    });
}

/// Extract the canonical callable signature and body fields of a function, method, or func literal.
#[inline]
pub(super) fn callable_parts(nodes: &[GoFlatNode], node: GoNode) -> CallableParts {
    let mut parts = CallableParts {
        receiver: NodeSlot::Absent,
        type_parameters: NodeSlot::Absent,
        parameters: NodeSlot::Absent,
        result: NodeSlot::Absent,
        body: NodeSlot::Absent,
    };
    for_each_child(nodes, node, |child, cflat| {
        let field = cflat.field();
        if field == GoField::Receiver {
            parts.receiver = NodeSlot::Present(child);
        } else if field == GoField::TypeParameters {
            parts.type_parameters = NodeSlot::Present(child);
        } else if field == GoField::Parameters {
            parts.parameters = NodeSlot::Present(child);
        } else if field == GoField::Result {
            parts.result = NodeSlot::Present(child);
        } else if field == GoField::Body {
            parts.body = NodeSlot::Present(child);
        } else {
            // Name or unfielded child.
        }
    });
    parts
}

/// Visit every declared parameter identifier `(name_node, param_decl_node)` in a `parameter_list`.
pub(super) fn for_each_param_decl_name(
    nodes: &[GoFlatNode],
    list: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, list, |param, pflat| {
        if matches!(
            pflat.kind(),
            GoNodeKind::ParameterDeclaration | GoNodeKind::VariadicParameterDeclaration
        ) {
            for_each_child_with_field(nodes, param, GoField::Name, |name| visit(name, param));
        }
    });
}

/// Visit every declared type parameter identifier `(name_node, type_param_decl)` in a `type_parameter_list`.
pub(super) fn for_each_type_param_name(
    nodes: &[GoFlatNode],
    list: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, list, |decl, dflat| {
        if dflat.kind() == GoNodeKind::TypeParameterDeclaration {
            for_each_child_with_field(nodes, decl, GoField::Name, |name| visit(name, decl));
        }
    });
}

/// Visit every `name` identifier child of a `var_spec` or `const_spec` in source order.
pub(super) fn for_each_value_spec_name(
    nodes: &[GoFlatNode],
    spec: GoNode,
    visit: impl FnMut(GoNode),
) {
    for_each_child_with_field(nodes, spec, GoField::Name, visit);
}

/// Visit every `(name_node, spec_node)` inside a `var_declaration` or `const_declaration`.
pub(super) fn for_each_decl_value_spec_name(
    nodes: &[GoFlatNode],
    decl: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, decl, |child, cflat| {
        if matches!(cflat.kind(), GoNodeKind::VarSpec | GoNodeKind::ConstSpec) {
            for_each_child_with_field(nodes, child, GoField::Name, |name| visit(name, child));
        } else if cflat.kind() == GoNodeKind::VarSpecList {
            for_each_child(nodes, child, |spec, sflat| {
                if matches!(sflat.kind(), GoNodeKind::VarSpec | GoNodeKind::ConstSpec) {
                    for_each_child_with_field(nodes, spec, GoField::Name, |name| visit(name, spec));
                }
            });
        } else {
            // Non-spec child.
        }
    });
}

/// Visit every `(name_node, spec_node)` inside a `type_declaration`.
pub(super) fn for_each_type_spec(
    nodes: &[GoFlatNode],
    decl: GoNode,
    mut visit: impl FnMut(GoNode, GoNode),
) {
    for_each_child(nodes, decl, |child, cflat| {
        if matches!(cflat.kind(), GoNodeKind::TypeSpec | GoNodeKind::TypeAlias)
            && let NodeSlot::Present(name) = schemas::child_by_field(nodes, child, GoField::Name)
        {
            visit(name, child);
        }
    });
}

/// Visit every `identifier` node on the LHS `expression_list` of a short variable declaration.
pub(super) fn for_each_short_var_ident(
    nodes: &[GoFlatNode],
    lhs: GoNode,
    mut visit: impl FnMut(GoNode),
) {
    for_each_child(nodes, lhs, |item, iflat| {
        if iflat.kind() == GoNodeKind::Identifier {
            visit(item);
        }
    });
}

#[cfg(test)]
#[path = "go_scope_test.rs"]
mod tests;
