//! Scope-aware Rust `SyntaxProperty::QualifiedName` resolution over a borrowed Rowan green tree.

use super::super::constants::{PATH_SEPARATOR, SELF_SEGMENT};
use super::super::schemas::{self, GreenChild};
use super::super::types::{GreenView, QualifiedSpanKey, QualifiedText};
use super::binding_syntax::{self as syn, DirectName, UseRename};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};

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
#[derive(Clone, Copy, PartialEq, Eq)]
enum RaScopeKind {
    /// Block, module, or closure frame (inherits enclosing value locals).
    Block,
    /// `fn` item boundary (blocks enclosing value locals from leaking into nested `fn`).
    Function,
}

/// One lexical scope frame for Rust `SyntaxProperty::QualifiedName`.
struct RaScope {
    /// Whether this frame is a `fn` item boundary.
    kind: RaScopeKind,
    /// Value-namespace bindings (`let`, params, `fn`, `const`, `static`, `use`).
    values: FxHashMap<BindingKey, RaBinding>,
    /// Type/module-namespace bindings (`use`, `mod`, `struct`, `enum`, `trait`, `type`).
    types: FxHashMap<BindingKey, RaBinding>,
}

impl RaScope {
    /// Allocate an empty block-level lexical scope frame.
    fn block() -> Self {
        Self::with_kind(RaScopeKind::Block)
    }

    /// Allocate an empty lexical scope frame of `kind`.
    fn with_kind(kind: RaScopeKind) -> Self {
        Self {
            kind,
            values: FxHashMap::with_hasher(FxBuildHasher),
            types: FxHashMap::with_hasher(FxBuildHasher),
        }
    }
}

/// Rust path lookup namespace (`PATH_EXPR` resolves single segments in values, `PATH_TYPE` in types).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RaNamespace {
    /// Expression / value namespace.
    Value,
    /// Type / module namespace.
    Type,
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
) -> FxHashMap<QualifiedSpanKey, QualifiedText> {
    let mut out = FxHashMap::with_hasher(FxBuildHasher);
    let mut scopes = vec![RaScope::block()];
    precollect_container_bindings(root, &mut scopes);
    walk_ra_children(root, bom, &mut scopes, &mut out);
    out
}

/// Pre-collect all `USE_TREE` imports inside a single `USE` item.
fn precollect_use_item(use_node: GreenView<'_>, scope: &mut RaScope) {
    for item in schemas::green_children(use_node) {
        if let GreenChild::Node { green, .. } = item
            && schemas::raw_kind(green.0.kind().0) == SyntaxKind::USE_TREE
        {
            collect_use_tree(green, scope);
        }
    }
}

/// Pre-collect direct `USE` imports and item declarations inside a Rust module or statement list.
fn precollect_container_bindings(container: GreenView<'_>, scopes: &mut [RaScope]) {
    let Some(scope) = scopes.last_mut() else {
        return;
    };
    for child in schemas::green_children(container) {
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        let kind = schemas::raw_kind(green.0.kind().0);
        if kind == SyntaxKind::USE {
            precollect_use_item(green, scope);
        } else if matches!(
            kind,
            SyntaxKind::FN | SyntaxKind::CONST | SyntaxKind::STATIC
        ) {
            if let DirectName::Present { name, .. } =
                syn::direct_name_info(green, Offset::from(0_u32))
            {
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
            if let DirectName::Present { name, .. } =
                syn::direct_name_info(green, Offset::from(0_u32))
            {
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

/// Record one `IDENT_PAT` node as `RaBinding::Local` in the active scope.
fn record_ident_pat(node: GreenView<'_>, scopes: &mut [RaScope]) {
    if schemas::raw_kind(node.0.kind().0) == SyntaxKind::IDENT_PAT
        && let DirectName::Present { name, .. } = syn::direct_name_info(node, Offset::from(0_u32))
        && let Some(scope) = scopes.last_mut()
    {
        drop(
            scope
                .values
                .insert(BindingKey(name.0.into()), RaBinding::Local),
        );
    }
}

/// Whether `kind` is a pattern or parameter container descended by `bind_ra_pat`.
const fn is_bindable_pat_node(kind: SyntaxKind) -> Flag {
    if matches!(syn::is_binding_pat_kind(kind), Flag::Raised) || matches!(kind, SyntaxKind::PARAM) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Iteratively bind all identifier pattern names inside `root` as `RaBinding::Local`.
fn bind_ra_pat(root: GreenView<'_>, scopes: &mut [RaScope]) {
    record_ident_pat(root, scopes);
    let mut stack = vec![schemas::green_children(root)];
    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        if is_bindable_pat_node(schemas::raw_kind(green.0.kind().0)) == Flag::Raised {
            record_ident_pat(green, scopes);
            stack.push(schemas::green_children(green));
        }
    }
}

/// Walk direct children of `parent` maintaining exact byte offsets.
fn walk_ra_children(
    parent: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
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
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
) {
    let kind = if schemas::raw_kind(node.0.kind().0) == SyntaxKind::FN {
        RaScopeKind::Function
    } else {
        RaScopeKind::Block
    };
    scopes.push(RaScope::with_kind(kind));
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if schemas::raw_kind(sub.kind().0) == SyntaxKind::PARAM_LIST {
                walk_ra_children(GreenView(sub), Offset::from(cursor), scopes, out);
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

/// Walk a Rust `LET_STMT` or `LET_EXPR`, visiting initializer/type before binding the pattern.
fn walk_ra_let_binding(
    node: GreenView<'_>,
    start: Offset,
    scopes: &mut Vec<RaScope>,
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
) {
    let mut pat_node = FoundGreen::Absent;
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if syn::is_pat_kind(schemas::raw_kind(sub.kind().0)) == Flag::Raised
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
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
) {
    scopes.push(RaScope::block());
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
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
) {
    let mut pat_node = FoundGreen::Absent;
    let mut block = FoundBlock::Absent;
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            let sub_kind = schemas::raw_kind(sub.kind().0);
            if syn::is_pat_kind(sub_kind) == Flag::Raised && matches!(pat_node, FoundGreen::Absent)
            {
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
    scopes.push(RaScope::block());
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
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
) {
    scopes.push(RaScope::block());
    let mut cursor = u32::from(start);
    for child in node.0.children() {
        let len = u32::from(child.text_len());
        if let NodeOrToken::Node(sub) = child {
            if syn::is_pat_kind(schemas::raw_kind(sub.kind().0)) == Flag::Raised {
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
    out: &mut FxHashMap<QualifiedSpanKey, QualifiedText>,
) {
    let kind = schemas::raw_kind(node.0.kind().0);
    if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
        return;
    }
    if kind == SyntaxKind::PATH_EXPR {
        if let ResolvedPath::Text(resolved) = resolve_ra_path_expr(node, scopes, RaNamespace::Value)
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
                let mut mod_scopes = vec![RaScope::block()];
                precollect_container_bindings(GreenView(sub), &mut mod_scopes);
                walk_ra_children(GreenView(sub), Offset::from(cursor), &mut mod_scopes, out);
            }
            cursor = cursor.saturating_add(len);
        }
        return;
    }
    if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
        scopes.push(RaScope::block());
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
        scopes.push(RaScope::block());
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

/// Append `segs` onto `prefix`, honoring `self` as referring to the enclosing prefix.
fn append_use_segments(prefix: &mut String, segs: &[LexemeText<'_>]) {
    if segs.is_empty() || (!prefix.is_empty() && matches!(segs, [only] if only.0 == SELF_SEGMENT)) {
        return;
    }
    for seg in segs {
        if !prefix.is_empty() {
            prefix.push_str(PATH_SEPARATOR);
        }
        prefix.push_str(seg.0);
    }
}

/// Insert one leaf `use` import into both value and type namespaces of `scope`.
fn insert_use_binding(scope: &mut RaScope, full: &str, rename: UseRename<'_>) {
    if full.is_empty() {
        return;
    }
    let local = match rename {
        UseRename::Discard => return,
        UseRename::Alias { name, .. } => BindingKey(name.0.into()),
        UseRename::None => BindingKey(full.rsplit(PATH_SEPARATOR).next().unwrap_or(full).into()),
    };
    let path_val = QualifiedText(Box::from(full));
    drop(
        scope
            .values
            .insert(local.clone(), RaBinding::Use(path_val.clone())),
    );
    drop(scope.types.insert(local, RaBinding::Use(path_val)));
}

/// Inspect one `USE_TREE`, append its segments to `prefix`, and either insert a leaf or return its nested list.
fn enter_use_tree<'ast>(
    tree: GreenView<'ast>,
    prefix: &mut String,
    segs: &mut Vec<LexemeText<'ast>>,
    scope: &mut RaScope,
) -> FoundGreen<'ast> {
    segs.clear();
    let mut rename = UseRename::None;
    let mut list = FoundGreen::Absent;
    let mut is_star = Flag::Lowered;
    for child in schemas::green_children(tree) {
        match child {
            GreenChild::Node { green, .. } => {
                let kind = schemas::raw_kind(green.0.kind().0);
                if kind == SyntaxKind::PATH {
                    collect_path_segments(green, segs);
                } else if kind == SyntaxKind::RENAME {
                    rename = syn::parse_use_rename(green, Offset::from(0_u32));
                } else if kind == SyntaxKind::USE_TREE_LIST {
                    list = FoundGreen::Node(green);
                } else {
                    // Other children inside USE_TREE do not introduce aliases.
                }
            }
            GreenChild::Token {
                kind: SyntaxKind::STAR,
                ..
            } => is_star = Flag::Raised,
            GreenChild::Token { .. } => {}
        }
    }
    append_use_segments(prefix, segs);
    if matches!(list, FoundGreen::Node(_)) {
        return list;
    }
    if is_star == Flag::Lowered {
        insert_use_binding(scope, prefix, rename);
    }
    FoundGreen::Absent
}

/// Iteratively flatten one `USE_TREE` (`a::b::{self, c as d, e as _}`) into both namespaces.
fn collect_use_tree(root: GreenView<'_>, scope: &mut RaScope) {
    let mut prefix = String::new();
    let mut segs = Vec::new();
    let mut stack = Vec::new();
    if let FoundGreen::Node(list) = enter_use_tree(root, &mut prefix, &mut segs, scope) {
        stack.push((schemas::green_children(list), 0_usize));
    }
    while let Some((iter, saved_len)) = stack.last_mut() {
        let Some(child) = iter.next() else {
            prefix.truncate(*saved_len);
            drop(stack.pop());
            continue;
        };
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        if schemas::raw_kind(green.0.kind().0) != SyntaxKind::USE_TREE {
            continue;
        }
        let before_len = prefix.len();
        if let FoundGreen::Node(list) = enter_use_tree(green, &mut prefix, &mut segs, scope) {
            stack.push((schemas::green_children(list), before_len));
        } else {
            prefix.truncate(before_len);
        }
    }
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

/// Iteratively extract ordered identifier/keyword segments from a Rust `PATH` green node.
fn collect_path_segments<'ast>(path: GreenView<'ast>, out: &mut Vec<LexemeText<'ast>>) {
    let mut stack = vec![schemas::green_children(path)];
    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        let kind = schemas::raw_kind(green.0.kind().0);
        if kind == SyntaxKind::PATH {
            stack.push(schemas::green_children(green));
        } else if kind == SyntaxKind::PATH_SEGMENT {
            collect_path_segment(green, out);
        } else {
            // Other nodes inside PATH are not segment identifiers.
        }
    }
}

/// Resolve a Rust `PATH_EXPR` or `PATH_TYPE` node through active lexical scopes.
fn resolve_ra_path_expr(green: GreenView<'_>, scopes: &[RaScope], ns: RaNamespace) -> ResolvedPath {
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
