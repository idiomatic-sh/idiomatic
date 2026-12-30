//! Shared authoritative Go scope, declaration, callable, and import-identity helpers on flat nodes.

use super::super::constants::{BLANK_IDENT, EMPTY_TEXT};
use super::super::schemas;
use super::super::types::{GoLocalName, GoNode, IdentSlice, ImportPath, NodeSlot, SourceText};
use super::literals;
use ryo_language::Flag;
use ryo_parser::FlatNode;
use ryo_parser_go::{GoField, GoNodeKind, GoOperator, GoTokenKind};
use std::borrow::Cow;

/// Wrap a borrowed Go identifier slice into a zero-allocation [`GoLocalName`].
#[inline]
pub(super) const fn local_name(slice: IdentSlice<'_>) -> GoLocalName<'_> {
    GoLocalName(Cow::Borrowed(slice.0))
}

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
        local_name: GoLocalName<'a>,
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

/// Direct child node handle paired with its fetched 16-byte flat node payload.
#[derive(Clone, Copy)]
pub(super) struct GoChildEntry {
    /// Preorder child handle.
    pub node: GoNode,
    /// Fetched 16-byte flat node record.
    pub flat: FlatNode<GoNodeKind, GoField>,
}

/// Declaration identifier paired with its enclosing declaration or spec anchor node.
#[derive(Clone, Copy)]
pub(super) struct GoNamedChildEntry {
    /// Identifier node handle.
    pub name: GoNode,
    /// Enclosing declaration or spec anchor node handle.
    pub decl: GoNode,
}

/// Zero-allocation iterator over direct children of one flat Go AST node.
pub(super) struct GoChildIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Next direct child preorder index.
    idx: GoNode,
    /// Exclusive subtree end index of the parent node.
    end: GoNode,
}

impl Iterator for GoChildIter<'_> {
    type Item = GoChildEntry;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.idx.0 >= self.end.0 {
            return None;
        }
        let flat = *self.nodes.get(schemas::u32_to_usize(self.idx.0))?;
        let node = self.idx;
        self.idx = GoNode(u32::from(flat.subtree_end()));
        Some(GoChildEntry { node, flat })
    }
}

/// Iterate over every direct child of `owner` in preorder index order without allocation.
#[inline]
pub(super) fn children(nodes: &[FlatNode<GoNodeKind, GoField>], owner: GoNode) -> GoChildIter<'_> {
    let end = match nodes.get(schemas::u32_to_usize(owner.0)) {
        Some(&pflat) => GoNode(u32::from(pflat.subtree_end())),
        None => GoNode(0_u32),
    };
    GoChildIter {
        nodes,
        idx: GoNode(owner.0.saturating_add(1_u32)),
        end,
    }
}

/// Zero-allocation iterator over direct children of one node matching a specific [`GoField`].
pub(super) struct GoFieldChildIter<'a> {
    /// Underlying direct-child cursor.
    inner: GoChildIter<'a>,
    /// Required field role.
    field: GoField,
}

impl Iterator for GoFieldChildIter<'_> {
    type Item = GoNode;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        for entry in self.inner.by_ref() {
            if entry.flat.field() == self.field {
                return Some(entry.node);
            }
        }
        None
    }
}

/// Iterate over every direct child of `owner` whose field matches `field`.
#[inline]
pub(super) fn children_with_field(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    owner: GoNode,
    field: GoField,
) -> GoFieldChildIter<'_> {
    GoFieldChildIter {
        inner: children(nodes, owner),
        field,
    }
}

/// Nested child-list cursor state avoiding `Option` in production declarations.
enum ChildCursor<'a> {
    /// No nested child list is currently being drained.
    Idle,
    /// Currently draining a nested child list.
    Active(GoChildIter<'a>),
}

/// Active declaration anchor paired with its `name` field iterator.
struct GoActiveNamedIter<'a> {
    /// Enclosing declaration anchor node.
    decl: GoNode,
    /// Iterator over `name` field children of `decl`.
    names: GoFieldChildIter<'a>,
}

/// Nested named-child cursor state avoiding `Option` in production declarations.
enum NamedCursor<'a> {
    /// No active declaration anchor is currently being drained.
    Idle,
    /// Currently draining `name` children of one declaration anchor.
    Active(GoActiveNamedIter<'a>),
}

/// Zero-allocation iterator over every `import_spec` inside an `import_declaration`.
pub(super) struct GoImportSpecIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Direct children of the `import_declaration`.
    outer: GoChildIter<'a>,
    /// Active cursor over an `import_spec_list`, if currently scanning one.
    list: ChildCursor<'a>,
}

impl Iterator for GoImportSpecIter<'_> {
    type Item = GoNode;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let ChildCursor::Active(list) = &mut self.list {
                if let Some(entry) = list.next() {
                    if entry.flat.kind() == GoNodeKind::ImportSpec {
                        return Some(entry.node);
                    }
                    continue;
                }
                self.list = ChildCursor::Idle;
            }
            let entry = self.outer.next()?;
            if entry.flat.kind() == GoNodeKind::ImportSpec {
                return Some(entry.node);
            }
            if entry.flat.kind() == GoNodeKind::ImportSpecList {
                self.list = ChildCursor::Active(children(self.nodes, entry.node));
            }
        }
    }
}

/// Iterate over every `import_spec` inside an `import_declaration` in source order.
pub(super) fn import_specs(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    decl: GoNode,
) -> GoImportSpecIter<'_> {
    GoImportSpecIter {
        nodes,
        outer: children(nodes, decl),
        list: ChildCursor::Idle,
    }
}

/// Zero-allocation iterator over `(name, param_decl)` pairs inside a `parameter_list`.
pub(super) struct GoParamDeclNameIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Direct children of the `parameter_list`.
    outer: GoChildIter<'a>,
    /// Active parameter declaration and its `name` field cursor.
    active: NamedCursor<'a>,
}

impl Iterator for GoParamDeclNameIter<'_> {
    type Item = GoNamedChildEntry;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let NamedCursor::Active(active) = &mut self.active {
                if let Some(name) = active.names.next() {
                    return Some(GoNamedChildEntry {
                        name,
                        decl: active.decl,
                    });
                }
                self.active = NamedCursor::Idle;
            }
            let entry = self.outer.next()?;
            if matches!(
                entry.flat.kind(),
                GoNodeKind::ParameterDeclaration | GoNodeKind::VariadicParameterDeclaration
            ) {
                self.active = NamedCursor::Active(GoActiveNamedIter {
                    decl: entry.node,
                    names: children_with_field(self.nodes, entry.node, GoField::Name),
                });
            }
        }
    }
}

/// Iterate over every declared parameter identifier `(name, decl)` in a `parameter_list`.
pub(super) fn param_decl_names(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    list: GoNode,
) -> GoParamDeclNameIter<'_> {
    GoParamDeclNameIter {
        nodes,
        outer: children(nodes, list),
        active: NamedCursor::Idle,
    }
}

/// Zero-allocation iterator over `(name, type_param_decl)` pairs inside a `type_parameter_list`.
pub(super) struct GoTypeParamNameIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Direct children of the `type_parameter_list`.
    outer: GoChildIter<'a>,
    /// Active type parameter declaration and its `name` field cursor.
    active: NamedCursor<'a>,
}

impl Iterator for GoTypeParamNameIter<'_> {
    type Item = GoNamedChildEntry;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let NamedCursor::Active(active) = &mut self.active {
                if let Some(name) = active.names.next() {
                    return Some(GoNamedChildEntry {
                        name,
                        decl: active.decl,
                    });
                }
                self.active = NamedCursor::Idle;
            }
            let entry = self.outer.next()?;
            if entry.flat.kind() == GoNodeKind::TypeParameterDeclaration {
                self.active = NamedCursor::Active(GoActiveNamedIter {
                    decl: entry.node,
                    names: children_with_field(self.nodes, entry.node, GoField::Name),
                });
            }
        }
    }
}

/// Iterate over every declared type parameter identifier `(name, decl)` in a `type_parameter_list`.
pub(super) fn type_param_names(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    list: GoNode,
) -> GoTypeParamNameIter<'_> {
    GoTypeParamNameIter {
        nodes,
        outer: children(nodes, list),
        active: NamedCursor::Idle,
    }
}

/// Zero-allocation iterator over `var_spec` or `const_spec` nodes inside a `var_declaration` or `const_declaration`.
pub(super) struct GoDeclValueSpecIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Direct children of the declaration.
    outer: GoChildIter<'a>,
    /// Active cursor over a `var_spec_list`, if currently scanning one.
    list: ChildCursor<'a>,
}

impl Iterator for GoDeclValueSpecIter<'_> {
    type Item = GoNode;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let ChildCursor::Active(list) = &mut self.list {
                if let Some(entry) = list.next() {
                    if matches!(
                        entry.flat.kind(),
                        GoNodeKind::VarSpec | GoNodeKind::ConstSpec
                    ) {
                        return Some(entry.node);
                    }
                    continue;
                }
                self.list = ChildCursor::Idle;
            }
            let entry = self.outer.next()?;
            if matches!(
                entry.flat.kind(),
                GoNodeKind::VarSpec | GoNodeKind::ConstSpec
            ) {
                return Some(entry.node);
            }
            if entry.flat.kind() == GoNodeKind::VarSpecList {
                self.list = ChildCursor::Active(children(self.nodes, entry.node));
            }
        }
    }
}

/// Zero-allocation flat iterator over `(name, spec)` pairs inside a `var_declaration` or `const_declaration`.
pub(super) struct GoDeclValueSpecNameIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Specs yielded by the enclosing declaration.
    specs: GoDeclValueSpecIter<'a>,
    /// Active spec anchor and its `name` field cursor.
    active: NamedCursor<'a>,
}

impl Iterator for GoDeclValueSpecNameIter<'_> {
    type Item = GoNamedChildEntry;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let NamedCursor::Active(active) = &mut self.active {
                if let Some(name) = active.names.next() {
                    return Some(GoNamedChildEntry {
                        name,
                        decl: active.decl,
                    });
                }
                self.active = NamedCursor::Idle;
            }
            let spec = self.specs.next()?;
            self.active = NamedCursor::Active(GoActiveNamedIter {
                decl: spec,
                names: children_with_field(self.nodes, spec, GoField::Name),
            });
        }
    }
}

/// Iterate over every `(name, spec)` inside a `var_declaration` or `const_declaration`.
pub(super) fn decl_value_spec_names(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    decl: GoNode,
) -> GoDeclValueSpecNameIter<'_> {
    GoDeclValueSpecNameIter {
        nodes,
        specs: GoDeclValueSpecIter {
            nodes,
            outer: children(nodes, decl),
            list: ChildCursor::Idle,
        },
        active: NamedCursor::Idle,
    }
}

/// Zero-allocation iterator over `(name, spec)` pairs inside a `type_declaration`.
pub(super) struct GoTypeSpecIter<'a> {
    /// Flat preorder Go AST slice.
    nodes: &'a [FlatNode<GoNodeKind, GoField>],
    /// Direct children of the `type_declaration`.
    outer: GoChildIter<'a>,
}

impl Iterator for GoTypeSpecIter<'_> {
    type Item = GoNamedChildEntry;

    fn next(&mut self) -> Option<Self::Item> {
        for entry in self.outer.by_ref() {
            if matches!(
                entry.flat.kind(),
                GoNodeKind::TypeSpec | GoNodeKind::TypeAlias
            ) && let NodeSlot::Present(name) =
                schemas::child_by_field(self.nodes, entry.node, GoField::Name)
            {
                return Some(GoNamedChildEntry {
                    name,
                    decl: entry.node,
                });
            }
        }
        None
    }
}

/// Iterate over every `(name, spec)` inside a `type_declaration`.
pub(super) fn type_specs(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    decl: GoNode,
) -> GoTypeSpecIter<'_> {
    GoTypeSpecIter {
        nodes,
        outer: children(nodes, decl),
    }
}

/// Zero-allocation iterator over `identifier` nodes on the LHS `expression_list` of a short var decl.
pub(super) struct GoShortVarIdentIter<'a> {
    /// Direct children of the LHS expression list.
    outer: GoChildIter<'a>,
}

impl Iterator for GoShortVarIdentIter<'_> {
    type Item = GoNode;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        for entry in self.outer.by_ref() {
            if entry.flat.kind() == GoNodeKind::Identifier {
                return Some(entry.node);
            }
        }
        None
    }
}

/// Iterate over every `identifier` node on the LHS `expression_list` of a short variable declaration.
#[inline]
pub(super) fn short_var_idents(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    lhs: GoNode,
) -> GoShortVarIdentIter<'_> {
    GoShortVarIdentIter {
        outer: children(nodes, lhs),
    }
}

/// Resolve the concrete [`GoNodeKind`] of `node` inside `nodes` in O(1).
#[inline]
pub(super) fn kind_of(nodes: &[FlatNode<GoNodeKind, GoField>], node: GoNode) -> NodeKindLookup {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => NodeKindLookup::Known(flat.kind()),
        None => NodeKindLookup::Absent,
    }
}

/// Borrow source text for `node`.
#[inline]
pub(super) fn text_of<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'a>,
) -> IdentSlice<'a> {
    match nodes.get(schemas::u32_to_usize(node.0)) {
        Some(&flat) => IdentSlice(schemas::flat_text(flat, source)),
        None => IdentSlice(EMPTY_TEXT),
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
    nodes: &[FlatNode<GoNodeKind, GoField>],
    spec: GoNode,
    source: SourceText<'a>,
) -> ResolvedImport<'a> {
    let NodeSlot::Present(path_node) = schemas::child_by_field(nodes, spec, GoField::Path) else {
        return ResolvedImport::None;
    };
    let NodeKindLookup::Known(path_kind) = kind_of(nodes, path_node) else {
        return ResolvedImport::None;
    };
    let Ok(path_name) =
        literals::decode_go_string_cow(path_kind, text_of(nodes, path_node, source))
    else {
        return ResolvedImport::None;
    };
    let (local_name, ident_node) =
        if let NodeSlot::Present(name_node) = schemas::child_by_field(nodes, spec, GoField::Name) {
            let NodeKindLookup::Known(name_kind) = kind_of(nodes, name_node) else {
                return ResolvedImport::None;
            };
            if matches!(name_kind, GoNodeKind::BlankIdentifier | GoNodeKind::Dot) {
                return ResolvedImport::None;
            }
            (local_name(text_of(nodes, name_node, source)), name_node)
        } else {
            let derived = match &path_name.0 {
                Cow::Borrowed(borrowed) => local_name(default_import_name(IdentSlice(borrowed))),
                Cow::Owned(owned) => GoLocalName(Cow::Owned(
                    default_import_name(IdentSlice(owned.as_str())).0.to_owned(),
                )),
            };
            (derived, path_node)
        };
    if local_name.0.is_empty() || local_name.0.as_ref() == BLANK_IDENT {
        return ResolvedImport::None;
    }
    ResolvedImport::Bound {
        local_name,
        import_path: ImportPath(path_name.0),
        ident_node,
    }
}

/// Extract the canonical callable signature and body fields of a function, method, or func literal.
#[inline]
pub(super) fn callable_parts(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
) -> CallableParts {
    let mut parts = CallableParts {
        receiver: NodeSlot::Absent,
        type_parameters: NodeSlot::Absent,
        parameters: NodeSlot::Absent,
        result: NodeSlot::Absent,
        body: NodeSlot::Absent,
    };
    for entry in children(nodes, node) {
        let field = entry.flat.field();
        if field == GoField::Receiver {
            parts.receiver = NodeSlot::Present(entry.node);
        } else if field == GoField::TypeParameters {
            parts.type_parameters = NodeSlot::Present(entry.node);
        } else if field == GoField::Parameters {
            parts.parameters = NodeSlot::Present(entry.node);
        } else if field == GoField::Result {
            parts.result = NodeSlot::Present(entry.node);
        } else if field == GoField::Body {
            parts.body = NodeSlot::Present(entry.node);
        } else {
            // Name or unfielded child.
        }
    }
    parts
}

#[cfg(test)]
#[path = "go_scope_test.rs"]
mod tests;
