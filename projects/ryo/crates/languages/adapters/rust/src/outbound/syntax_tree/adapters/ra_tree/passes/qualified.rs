//! Scope-aware Rust `SyntaxProperty::QualifiedName` resolution over a borrowed Rowan green tree.

use super::super::constants::{EMPTY_TEXT, PATH_SEPARATOR, SELF_SEGMENT};
use super::super::schemas;
use super::super::types::{GreenView, QualifiedText, QualifiedSpanKey};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use ryo_language::{Flag, Offset};
use std::collections::HashMap;

/// Owned lexical identifier key inside a Rust scope table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct BindingKey(Box<str>);

/// Lexical binding tracked while computing Rust `SyntaxProperty::QualifiedName`.
#[derive(Clone)]
enum RaBinding {
    /// Imported path introduced by a `use` declaration in lexical scope.
    Use(QualifiedText),
    /// Item name (`fn`, `struct`, `const`, etc.) visible across nested items.
    Item,
    /// Local variable or parameter binding NOT captured by nested `fn` items.
    Local,
}

/// Lexical frame kind for Rust nested `fn` capture isolation.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum RaScopeKind {
    /// Block, module, or closure frame (inherits enclosing value locals).
    #[default]
    Block,
    /// `fn` item boundary (blocks enclosing value locals from leaking into nested `fn`).
    Function,
}

/// One lexical scope frame for Rust `SyntaxProperty::QualifiedName`.
#[derive(Default)]
struct RaScope {
    /// Whether this frame is a `fn` item boundary.
    kind: RaScopeKind,
    /// Value-namespace bindings (`let`, params, `fn`, `const`, `static`, `use`).
    values: HashMap<BindingKey, RaBinding>,
    /// Type/module-namespace bindings (`use`, `mod`, `struct`, `enum`, `trait`, `type`).
    types: HashMap<BindingKey, RaBinding>,
}

/// Alias target of a Rust `RENAME` node (`as foo` vs `as _`).
enum RenameTarget<'a> {
    /// No `as` rename clause present.
    None,
    /// Renamed to an explicit identifier (`as alias`).
    Alias(LexemeText<'a>),
    /// Anonymous trait-only import (`as _`) — introduces no lexical name.
    Discard,
}

/// Rust path lookup namespace (`PATH_EXPR` resolves single segments in values, `PATH_TYPE` in types).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RaNamespace {
    /// Expression / value namespace.
    Value,
    /// Type / module namespace.
    Type,
}

/// Result of looking up a direct item name on a green node.
enum FoundName<'a> {
    /// Node carries no direct identifier token.
    Absent,
    /// Direct identifier text.
    Text(LexemeText<'a>),
}

/// Result of resolving a path through lexical scopes.
enum ResolvedPath {
    /// Path node had no resolvable segments.
    Absent,
    /// Resolved qualified path text.
    Text(QualifiedText),
}

/// Optional borrowed green node found while scanning children.
enum FoundGreen<'ast> {
    /// No matching child node encountered yet.
    Absent,
    /// Matched child green node.
    Node(GreenView<'ast>),
}

/// Optional located block body inside a `for` expression.
enum FoundBlock<'ast> {
    /// Loop body block has not been seen yet.
    Absent,
    /// Loop body block with its source span.
    Block {
        /// Borrowed block green node.
        body: GreenView<'ast>,
        /// Block start byte offset.
        start: Offset,
        /// Block end byte offset.
        end: Offset,
    },
}

/// Collect scope-aware Rust `SyntaxProperty::QualifiedName` keyed by `QualifiedSpanKey`.
pub(in super::super) fn collect_qualified_names(
    root: GreenView<'_>,
    bom: Offset,
) -> HashMap<QualifiedSpanKey, QualifiedText> {
    let mut out = HashMap::new();
    let mut scopes = vec![RaScope::default()];
    precollect_container_bindings(root, &mut scopes);
    walk_ra_children(root, bom, &mut scopes, &mut out);
    out
}

/// Pre-collect direct `USE` imports and item declarations inside a Rust module or statement list.
fn precollect_container_bindings(container: GreenView<'_>, scopes: &mut [RaScope]) {
    let Some(scope) = scopes.last_mut() else {
        return;
    };
    for child in container.0.children() {
        let NodeOrToken::Node(node) = child else {
            continue;
        };
        let kind = schemas::raw_kind(node.kind().0);
        if kind == SyntaxKind::USE {
            for item in node.children() {
                if let NodeOrToken::Node(tree) = item
                    && schemas::raw_kind(tree.kind().0) == SyntaxKind::USE_TREE
                {
                    collect_use_tree(GreenView(tree), LexemeText(EMPTY_TEXT), scope);
                }
            }
        } else if matches!(kind, SyntaxKind::FN | SyntaxKind::CONST | SyntaxKind::STATIC) {
            if let FoundName::Text(name) = direct_item_name(GreenView(node)) {
                drop(
                    scope
                        .values
                        .insert(BindingKey(name.0.into()), RaBinding::Item),
                );
            }
        } else if matches!(
            kind,
            SyntaxKind::STRUCT
                | SyntaxKind::ENUM
                | SyntaxKind::TRAIT
                | SyntaxKind::TYPE_ALIAS
                | SyntaxKind::MODULE
        ) {
            if let FoundName::Text(name) = direct_item_name(GreenView(node)) {
                drop(
                    scope
                        .types
                        .insert(BindingKey(name.0.into()), RaBinding::Item),
                );
            }
        } else {
            // Other container children do not introduce hoisted bindings.
        }
    }
}

/// Extract the first `IDENT` token directly inside a `NAME` node.
fn name_node_ident(name: GreenView<'_>) -> FoundName<'_> {
    for tok in name.0.children() {
        if let NodeOrToken::Token(leaf_tok) = tok
            && schemas::raw_kind(leaf_tok.kind().0) == SyntaxKind::IDENT
        {
            return FoundName::Text(LexemeText(leaf_tok.text()));
        }
    }
    FoundName::Absent
}

/// Extract the direct `NAME` identifier of a Rust item node, if present.
fn direct_item_name(node: GreenView<'_>) -> FoundName<'_> {
    for child in node.0.children() {
        if let NodeOrToken::Node(sub) = child
            && schemas::raw_kind(sub.kind().0) == SyntaxKind::NAME
        {
            return name_node_ident(GreenView(sub));
        }
    }
    FoundName::Absent
}

/// Bind all identifier pattern names inside `pat` as `RaBinding::Local` in the active scope.
fn bind_ra_pat(node: GreenView<'_>, scopes: &mut [RaScope]) {
    let kind = schemas::raw_kind(node.0.kind().0);
    if kind == SyntaxKind::IDENT_PAT
        && let FoundName::Text(name) = direct_item_name(node)
        && let Some(scope) = scopes.last_mut()
    {
        drop(
            scope
                .values
                .insert(BindingKey(name.0.into()), RaBinding::Local),
        );
    }
    for child in node.0.children() {
        if let NodeOrToken::Node(sub) = child {
            let sub_kind = schemas::raw_kind(sub.kind().0);
            if matches!(
                sub_kind,
                SyntaxKind::IDENT_PAT
                    | SyntaxKind::TUPLE_PAT
                    | SyntaxKind::SLICE_PAT
                    | SyntaxKind::RECORD_PAT
                    | SyntaxKind::RECORD_PAT_FIELD_LIST
                    | SyntaxKind::RECORD_PAT_FIELD
                    | SyntaxKind::TUPLE_STRUCT_PAT
                    | SyntaxKind::OR_PAT
                    | SyntaxKind::REF_PAT
                    | SyntaxKind::BOX_PAT
                    | SyntaxKind::PAREN_PAT
                    | SyntaxKind::PARAM
            ) {
                bind_ra_pat(GreenView(sub), scopes);
            }
        }
    }
}

/// Whether `kind` is a Rust pattern production.
const fn is_ra_pat_kind(kind: SyntaxKind) -> Flag {
    if matches!(
        kind,
        SyntaxKind::IDENT_PAT
            | SyntaxKind::WILDCARD_PAT
            | SyntaxKind::TUPLE_PAT
            | SyntaxKind::SLICE_PAT
            | SyntaxKind::RECORD_PAT
            | SyntaxKind::TUPLE_STRUCT_PAT
            | SyntaxKind::OR_PAT
            | SyntaxKind::REF_PAT
            | SyntaxKind::BOX_PAT
            | SyntaxKind::PAREN_PAT
            | SyntaxKind::PATH_PAT
            | SyntaxKind::LITERAL_PAT
            | SyntaxKind::RANGE_PAT
            | SyntaxKind::REST_PAT
            | SyntaxKind::CONST_BLOCK_PAT
            | SyntaxKind::DEREF_PAT
            | SyntaxKind::MACRO_PAT
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Walk direct children of `parent` maintaining exact byte offsets.
fn walk_ra_children(
    parent: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    let mut cursor = u32::from(start);
    for child in parent.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(node) = child {
            walk_ra_node(
                GreenView(node),
                QualifiedSpanKey {
                    start: Offset::from(cursor),
                    end: Offset::from(cursor.saturating_add(len)),
                },
                scopes,
                out,
            );
        }
        cursor = cursor.saturating_add(len);
    }
}

/// Walk a Rust `FN` or `CLOSURE_EXPR` node with a parameter-binding scope frame.
fn walk_ra_param_scope(
    node: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    let kind = if schemas::raw_kind(node.0.kind().0) == SyntaxKind::FN {
        RaScopeKind::Function
    } else {
        RaScopeKind::Block
    };
    scopes.push(RaScope {
        kind,
        ..RaScope::default()
    });
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if schemas::raw_kind(sub.kind().0) == SyntaxKind::PARAM_LIST {
                walk_ra_children(GreenView(sub), Offset::from(cursor), scopes, out);
                for param in sub.children() {
                    if let NodeOrToken::Node(param_node) = param {
                        bind_ra_pat(GreenView(param_node), scopes);
                    }
                }
            } else {
                walk_ra_node(
                    GreenView(sub),
                    QualifiedSpanKey {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    },
                    scopes,
                    out,
                );
            }
        }
        cursor = cursor.saturating_add(len);
    }
    drop(scopes.pop());
}

/// Walk a Rust `LET_STMT` or `LET_EXPR`, visiting initializer/type before binding the pattern.
fn walk_ra_let_binding(
    node: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    let mut pat_node = FoundGreen::Absent;
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if is_ra_pat_kind(schemas::raw_kind(sub.kind().0)) == Flag::Raised
                && matches!(pat_node, FoundGreen::Absent)
            {
                pat_node = FoundGreen::Node(GreenView(sub));
            } else {
                walk_ra_node(
                    GreenView(sub),
                    QualifiedSpanKey {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    },
                    scopes,
                    out,
                );
            }
        }
        cursor = cursor.saturating_add(len);
    }
    if let FoundGreen::Node(pat) = pat_node {
        bind_ra_pat(pat, scopes);
    }
}

/// Walk a Rust `IF_EXPR`, scoping `if let` bindings strictly to the condition and then-branch.
fn walk_ra_if_expr(
    node: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    scopes.push(RaScope::default());
    let mut popped = Flag::Lowered;
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        match child {
            NodeOrToken::Token(tok)
                if schemas::raw_kind(tok.kind().0) == SyntaxKind::ELSE_KW
                    && popped == Flag::Lowered =>
            {
                drop(scopes.pop());
                popped = Flag::Raised;
            }
            NodeOrToken::Node(sub) => {
                walk_ra_node(
                    GreenView(sub),
                    QualifiedSpanKey {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    },
                    scopes,
                    out,
                );
            }
            NodeOrToken::Token(_) => {}
        }
        cursor = cursor.saturating_add(len);
    }
    if popped == Flag::Lowered {
        drop(scopes.pop());
    }
}

/// Walk a Rust `FOR_EXPR`, evaluating its iterable in outer scope before binding the loop pattern.
fn walk_ra_for_expr(
    node: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    let mut pat_node = FoundGreen::Absent;
    let mut block = FoundBlock::Absent;
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            let sub_kind = schemas::raw_kind(sub.kind().0);
            if is_ra_pat_kind(sub_kind) == Flag::Raised && matches!(pat_node, FoundGreen::Absent) {
                pat_node = FoundGreen::Node(GreenView(sub));
            } else if sub_kind == SyntaxKind::BLOCK_EXPR {
                block = FoundBlock::Block {
                    body: GreenView(sub),
                    start: Offset::from(cursor),
                    end: Offset::from(cursor.saturating_add(len)),
                };
            } else {
                walk_ra_node(
                    GreenView(sub),
                    QualifiedSpanKey {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    },
                    scopes,
                    out,
                );
            }
        }
        cursor = cursor.saturating_add(len);
    }
    scopes.push(RaScope::default());
    if let FoundGreen::Node(pat) = pat_node {
        bind_ra_pat(pat, scopes);
    }
    if let FoundBlock::Block {
        body,
        start: body_start,
        end: body_end,
    } = block
    {
        walk_ra_node(
            body,
            QualifiedSpanKey {
                start: body_start,
                end: body_end,
            },
            scopes,
            out,
        );
    }
    drop(scopes.pop());
}

/// Walk a Rust `MATCH_ARM` inside a pattern-binding scope frame.
fn walk_ra_match_arm(
    node: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    scopes.push(RaScope::default());
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if is_ra_pat_kind(schemas::raw_kind(sub.kind().0)) == Flag::Raised {
                bind_ra_pat(GreenView(sub), scopes);
            } else {
                walk_ra_node(
                    GreenView(sub),
                    QualifiedSpanKey {
                        start: Offset::from(cursor),
                        end: Offset::from(cursor.saturating_add(len)),
                    },
                    scopes,
                    out,
                );
            }
        }
        cursor = cursor.saturating_add(len);
    }
    drop(scopes.pop());
}

/// Recursively walk one Rust green node recording lexically scoped qualified names.
fn walk_ra_node(
    node: GreenView<'_>,
    span: QualifiedSpanKey,
    scopes: &mut Vec<RaScope>,
    out: &mut HashMap<QualifiedSpanKey, QualifiedText>,
) {
    let kind = schemas::raw_kind(node.0.kind().0);
    if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
        return;
    }
    if kind == SyntaxKind::PATH_EXPR {
        if let ResolvedPath::Text(resolved) =
            resolve_ra_path_expr(node, scopes, RaNamespace::Value)
        {
            drop(out.insert(span, resolved));
        }
        walk_ra_children(node, span.start, scopes, out);
        return;
    }
    if kind == SyntaxKind::PATH_TYPE {
        if let ResolvedPath::Text(resolved) = resolve_ra_path_expr(node, scopes, RaNamespace::Type)
        {
            drop(out.insert(span, resolved));
        }
        walk_ra_children(node, span.start, scopes, out);
        return;
    }
    if kind == SyntaxKind::PATH {
        if let ResolvedPath::Text(resolved) = resolve_ra_path(node, scopes, RaNamespace::Value)
            && !out.contains_key(&span)
        {
            drop(out.insert(span, resolved));
        }
        walk_ra_children(node, span.start, scopes, out);
        return;
    }
    if kind == SyntaxKind::MODULE {
        let mut cursor = u32::from(span.start);
        for child in node.0.children() {
            let len = u32::from(child.text_len());
            if let NodeOrToken::Node(sub) = child
                && schemas::raw_kind(sub.kind().0) == SyntaxKind::ITEM_LIST
            {
                let mut mod_scopes = vec![RaScope::default()];
                precollect_container_bindings(GreenView(sub), &mut mod_scopes);
                walk_ra_children(GreenView(sub), Offset::from(cursor), &mut mod_scopes, out);
            }
            cursor = cursor.saturating_add(len);
        }
        return;
    }
    if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
        scopes.push(RaScope::default());
        precollect_container_bindings(node, scopes);
        walk_ra_children(node, span.start, scopes, out);
        drop(scopes.pop());
        return;
    }
    if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
        walk_ra_param_scope(node, span.start, scopes, out);
        return;
    }
    if matches!(kind, SyntaxKind::LET_STMT | SyntaxKind::LET_EXPR) {
        walk_ra_let_binding(node, span.start, scopes, out);
        return;
    }
    if kind == SyntaxKind::IF_EXPR {
        walk_ra_if_expr(node, span.start, scopes, out);
        return;
    }
    if kind == SyntaxKind::WHILE_EXPR {
        scopes.push(RaScope::default());
        walk_ra_children(node, span.start, scopes, out);
        drop(scopes.pop());
        return;
    }
    if kind == SyntaxKind::FOR_EXPR {
        walk_ra_for_expr(node, span.start, scopes, out);
        return;
    }
    if kind == SyntaxKind::MATCH_ARM {
        walk_ra_match_arm(node, span.start, scopes, out);
        return;
    }
    walk_ra_children(node, span.start, scopes, out);
}

/// Read the alias or discard target from a Rust `RENAME` node.
fn parse_rename_target(node: GreenView<'_>) -> RenameTarget<'_> {
    let mut target = RenameTarget::None;
    for part in node.0.children() {
        match part {
            NodeOrToken::Token(tok)
                if schemas::raw_kind(tok.kind().0) == SyntaxKind::UNDERSCORE =>
            {
                target = RenameTarget::Discard;
            }
            NodeOrToken::Node(name) if schemas::raw_kind(name.kind().0) == SyntaxKind::NAME => {
                if let FoundName::Text(ident) = name_node_ident(GreenView(name)) {
                    target = RenameTarget::Alias(ident);
                }
            }
            NodeOrToken::Token(_) | NodeOrToken::Node(_) => {}
        }
    }
    target
}

/// Collect direct nested `USE_TREE` children from a `USE_TREE_LIST`.
fn collect_nested_use_trees<'ast>(list: GreenView<'ast>, nested: &mut Vec<GreenView<'ast>>) {
    for item in list.0.children() {
        if let NodeOrToken::Node(sub) = item
            && schemas::raw_kind(sub.kind().0) == SyntaxKind::USE_TREE
        {
            nested.push(GreenView(sub));
        }
    }
}

/// Recursively flatten one `USE_TREE` (`a::b::{self, c as d, e as _}`) into both namespaces.
fn collect_use_tree(tree: GreenView<'_>, prefix: LexemeText<'_>, scope: &mut RaScope) {
    let mut segs = Vec::new();
    let mut rename = RenameTarget::None;
    let mut nested = Vec::new();
    let mut is_star = Flag::Lowered;
    for child in tree.0.children() {
        match child {
            NodeOrToken::Node(node) => {
                let kind = schemas::raw_kind(node.kind().0);
                if kind == SyntaxKind::PATH {
                    collect_path_segments(GreenView(node), &mut segs);
                } else if kind == SyntaxKind::RENAME {
                    rename = parse_rename_target(GreenView(node));
                } else if kind == SyntaxKind::USE_TREE_LIST {
                    collect_nested_use_trees(GreenView(node), &mut nested);
                } else {
                    // Other children inside USE_TREE do not introduce aliases.
                }
            }
            NodeOrToken::Token(tok) => {
                if schemas::raw_kind(tok.kind().0) == SyntaxKind::STAR {
                    is_star = Flag::Raised;
                }
            }
        }
    }
    let joined = segs
        .iter()
        .map(|seg| seg.0)
        .collect::<Vec<_>>()
        .join(PATH_SEPARATOR);
    let full = if prefix.0.is_empty() {
        joined
    } else if joined.is_empty() || joined == SELF_SEGMENT {
        prefix.0.to_owned()
    } else {
        format!("{}{PATH_SEPARATOR}{joined}", prefix.0)
    };
    if !nested.is_empty() {
        for sub in nested {
            collect_use_tree(sub, LexemeText(&full), scope);
        }
        return;
    }
    if is_star == Flag::Raised || full.is_empty() {
        return;
    }
    let local = match rename {
        RenameTarget::Discard => return,
        RenameTarget::Alias(alias) => BindingKey(alias.0.into()),
        RenameTarget::None => {
            BindingKey(full.rsplit(PATH_SEPARATOR).next().unwrap_or(&full).into())
        }
    };
    let path_val = QualifiedText(full.into_boxed_str());
    drop(
        scope
            .values
            .insert(local.clone(), RaBinding::Use(path_val.clone())),
    );
    drop(scope.types.insert(local, RaBinding::Use(path_val)));
}

/// Push identifier or path-keyword tokens found inside a `NAME_REF` node.
fn collect_name_ref_tokens<'ast>(name_ref: GreenView<'ast>, out: &mut Vec<LexemeText<'ast>>) {
    for tok in name_ref.0.children() {
        if let NodeOrToken::Token(leaf_tok) = tok
            && matches!(
                schemas::raw_kind(leaf_tok.kind().0),
                SyntaxKind::IDENT
                    | SyntaxKind::SELF_KW
                    | SyntaxKind::SUPER_KW
                    | SyntaxKind::CRATE_KW
            )
        {
            out.push(LexemeText(leaf_tok.text()));
        }
    }
}

/// Push segment identifier or keyword tokens from a single `PATH_SEGMENT` node.
fn collect_path_segment<'ast>(segment: GreenView<'ast>, out: &mut Vec<LexemeText<'ast>>) {
    for part in segment.0.children() {
        match part {
            NodeOrToken::Node(name_ref)
                if schemas::raw_kind(name_ref.kind().0) == SyntaxKind::NAME_REF =>
            {
                collect_name_ref_tokens(GreenView(name_ref), out);
            }
            NodeOrToken::Token(leaf_tok)
                if matches!(
                    schemas::raw_kind(leaf_tok.kind().0),
                    SyntaxKind::SELF_KW | SyntaxKind::SUPER_KW | SyntaxKind::CRATE_KW
                ) =>
            {
                out.push(LexemeText(leaf_tok.text()));
            }
            NodeOrToken::Node(_) | NodeOrToken::Token(_) => {}
        }
    }
}

/// Extract ordered identifier/keyword segments from a Rust `PATH` green node.
fn collect_path_segments<'ast>(path: GreenView<'ast>, out: &mut Vec<LexemeText<'ast>>) {
    for child in path.0.children() {
        if let NodeOrToken::Node(node) = child {
            let kind = schemas::raw_kind(node.kind().0);
            if kind == SyntaxKind::PATH {
                collect_path_segments(GreenView(node), out);
            } else if kind == SyntaxKind::PATH_SEGMENT {
                collect_path_segment(GreenView(node), out);
            } else {
                // Other nodes inside PATH are not segment identifiers.
            }
        }
    }
}

/// Resolve a Rust `PATH_EXPR` or `PATH_TYPE` node through active lexical scopes.
fn resolve_ra_path_expr(
    green: GreenView<'_>,
    scopes: &[RaScope],
    ns: RaNamespace,
) -> ResolvedPath {
    for child in green.0.children() {
        if let NodeOrToken::Node(node) = child
            && schemas::raw_kind(node.kind().0) == SyntaxKind::PATH
        {
            return resolve_ra_path(GreenView(node), scopes, ns);
        }
    }
    ResolvedPath::Absent
}

/// Resolve a Rust `PATH` node through active lexical scopes.
fn resolve_ra_path(path_node: GreenView<'_>, scopes: &[RaScope], ns: RaNamespace) -> ResolvedPath {
    let mut segs = Vec::new();
    collect_path_segments(path_node, &mut segs);
    let Some((&head, rest)) = segs.split_first() else {
        return ResolvedPath::Absent;
    };
    let lookup_key = BindingKey(head.0.into());
    let mut resolved_head = head.0;
    if rest.is_empty() && ns == RaNamespace::Value {
        let mut crossed_fn = Flag::Lowered;
        for scope in scopes.iter().rev() {
            if let Some(binding) = scope.values.get(&lookup_key) {
                match binding {
                    RaBinding::Use(full) => {
                        resolved_head = full.0.as_ref();
                        break;
                    }
                    RaBinding::Item => {
                        resolved_head = head.0;
                        break;
                    }
                    RaBinding::Local if crossed_fn == Flag::Lowered => {
                        resolved_head = head.0;
                        break;
                    }
                    RaBinding::Local => {}
                }
            }
            if scope.kind == RaScopeKind::Function {
                crossed_fn = Flag::Raised;
            }
        }
    } else {
        for scope in scopes.iter().rev() {
            if let Some(binding) = scope.types.get(&lookup_key) {
                match binding {
                    RaBinding::Use(full) => resolved_head = full.0.as_ref(),
                    RaBinding::Item | RaBinding::Local => resolved_head = head.0,
                }
                break;
            }
        }
    }
    if rest.is_empty() {
        return ResolvedPath::Text(QualifiedText(resolved_head.into()));
    }
    let mut out = String::from(resolved_head);
    for seg in rest {
        out.push_str(PATH_SEPARATOR);
        out.push_str(seg.0);
    }
    ResolvedPath::Text(QualifiedText(out.into_boxed_str()))
}
