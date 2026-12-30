//! Scope tables, `use`-tree flattening, pattern binding, and path lookup for Rust qualified names.

use super::super::constants::{PATH_SEPARATOR, SELF_SEGMENT};
use super::super::schemas;
use super::super::types::{
    GreenChild, GreenView, NameRefToken, PrefixLen, QualifiedText, UsePrefix,
};
use super::binding_syntax::{self as syn, DirectName, UseRename};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};

/// Owned lexical identifier key inside a Rust scope table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct BindingKey(Box<str>);

/// Lexical binding tracked while computing Rust `SyntaxProperty::QualifiedName`.
#[derive(Clone)]
pub(super) enum RaBinding {
    /// Imported path introduced by a `use` declaration in lexical scope.
    Use(QualifiedText),
    /// Item name (`fn`, `struct`, `const`, etc.) visible across nested items.
    Item,
    /// Local variable or parameter binding NOT captured by nested `fn` items.
    Local,
}

/// Lexical frame kind for Rust nested `fn` capture isolation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RaScopeKind {
    /// Block, module, or closure frame (inherits enclosing value locals).
    Block,
    /// `fn` item boundary (blocks enclosing value locals from leaking into nested `fn`).
    Function,
}

/// One lexical scope frame for Rust `SyntaxProperty::QualifiedName`.
pub(super) struct RaScope {
    /// Whether this frame is a `fn` item boundary.
    pub kind: RaScopeKind,
    /// Value-namespace bindings (`let`, params, `fn`, `const`, `static`, `use`).
    pub values: FxHashMap<BindingKey, RaBinding>,
    /// Type/module-namespace bindings (`use`, `mod`, `struct`, `enum`, `trait`, `type`).
    pub types: FxHashMap<BindingKey, RaBinding>,
}

impl RaScope {
    /// Allocate an empty block-level lexical scope frame.
    pub(super) fn block() -> Self {
        Self::with_kind(RaScopeKind::Block)
    }

    /// Allocate an empty lexical scope frame of `kind`.
    pub(super) fn with_kind(kind: RaScopeKind) -> Self {
        Self {
            kind,
            values: FxHashMap::with_hasher(FxBuildHasher),
            types: FxHashMap::with_hasher(FxBuildHasher),
        }
    }
}

/// Rust path lookup namespace (`PATH_EXPR` resolves single segments in values, `PATH_TYPE` in types).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RaNamespace {
    /// Expression / value namespace.
    Value,
    /// Type / module namespace.
    Type,
}

/// Result of resolving a path through lexical scopes.
pub(super) enum ResolvedPath {
    /// Path node had no resolvable segments.
    Absent,
    /// Resolved qualified path text.
    Text(QualifiedText),
}

/// Optional borrowed green node found while scanning children.
#[derive(Clone, Copy)]
pub(super) enum FoundGreen<'ast> {
    /// No matching child node encountered yet.
    Absent,
    /// Matched child green node.
    Node(GreenView<'ast>),
}

/// Completion payload for finishing one `USE_TREE` after its leading `PATH` segments are read.
#[derive(Clone, Copy)]
struct FinishTreeItem<'ast> {
    /// Optional nested `USE_TREE_LIST` node.
    list: FoundGreen<'ast>,
    /// Optional rename clause (`as foo` / `as _`).
    rename: UseRename<'ast>,
    /// Whether this tree is a glob `*` import.
    is_star: Flag,
    /// `prefix.0.len()` before entering this `USE_TREE`.
    saved_len: PrefixLen,
}

/// Work item on the single-loop `use`-tree and nested-path flattener worklist.
enum UseWork<'ast> {
    /// Expand one `USE` item into its direct `USE_TREE` children.
    UseStmt(GreenView<'ast>),
    /// Enter one `USE_TREE` node.
    Tree(GreenView<'ast>),
    /// Collect segments from a nested `PATH` node into `UseTreeCollector::segs`.
    Path(GreenView<'ast>),
    /// Record one `PATH_SEGMENT` identifier in exact left-to-right source order.
    PathSeg(GreenView<'ast>),
    /// Finish one `USE_TREE` after its leading `PATH` segments have been collected.
    FinishTree(FinishTreeItem<'ast>),
    /// Restore `prefix` back to `saved_len` after a `USE_TREE_LIST` finishes.
    RestorePrefix(PrefixLen),
}

/// Reusable single-worklist collector flattening `use` items into one `RaScope`.
struct UseTreeCollector<'scope, 'ast> {
    /// Active lexical scope receiving imported bindings.
    scope: &'scope mut RaScope,
    /// Shared canonical `::`-separated prefix buffer across nested `USE_TREE_LIST`s.
    prefix: UsePrefix,
    /// Scratch buffer accumulating segments of the current `PATH` node.
    segs: Vec<LexemeText<'ast>>,
    /// Explicit LIFO traversal stack across `USE_TREE` and `PATH` nodes.
    stack: Vec<UseWork<'ast>>,
}

impl<'ast> UseTreeCollector<'_, 'ast> {
    /// Enqueue direct `USE_TREE` children of one `USE` statement in source order.
    fn push_use_stmt(&mut self, use_node: GreenView<'ast>) {
        let base = self.stack.len();
        for item in schemas::green_children(use_node) {
            if let GreenChild::Node { green, .. } = item
                && schemas::raw_kind(green.0.kind().0) == SyntaxKind::USE_TREE
            {
                self.stack.push(UseWork::Tree(green));
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Enqueue child `PATH` and `PATH_SEGMENT` nodes of one `PATH` in left-to-right order.
    fn expand_path(&mut self, path: GreenView<'ast>) {
        let base = self.stack.len();
        for child in schemas::green_children(path) {
            let GreenChild::Node { green, .. } = child else {
                continue;
            };
            let kind = schemas::raw_kind(green.0.kind().0);
            if kind == SyntaxKind::PATH {
                self.stack.push(UseWork::Path(green));
            } else if kind == SyntaxKind::PATH_SEGMENT {
                self.stack.push(UseWork::PathSeg(green));
            } else {
                // Other nodes inside PATH are not segment identifiers.
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Append segment identifier or keyword tokens from one `PATH_SEGMENT` into `self.segs`.
    fn push_path_segment(&mut self, segment: GreenView<'ast>) {
        for part in segment.0.children() {
            match part {
                NodeOrToken::Node(name_ref)
                    if schemas::raw_kind(name_ref.kind().0) == SyntaxKind::NAME_REF =>
                {
                    if let NameRefToken::Found { text, kind, .. } =
                        schemas::name_ref_token(GreenView(name_ref))
                        && kind != SyntaxKind::SELF_TYPE_KW
                    {
                        self.segs.push(text);
                    }
                }
                NodeOrToken::Token(leaf_tok)
                    if matches!(
                        schemas::raw_kind(leaf_tok.kind().0),
                        SyntaxKind::SELF_KW | SyntaxKind::SUPER_KW | SyntaxKind::CRATE_KW
                    ) =>
                {
                    self.segs.push(LexemeText(leaf_tok.text()));
                }
                NodeOrToken::Node(_) | NodeOrToken::Token(_) => {}
            }
        }
    }

    /// Inspect one `USE_TREE` and enqueue its path and completion steps onto `self.stack`.
    fn enter_tree(&mut self, tree: GreenView<'ast>) {
        self.segs.clear();
        if self.segs.capacity() > 16_usize {
            self.segs.shrink_to(16_usize);
        }
        let saved_len = PrefixLen(self.prefix.0.len());
        let mut path_node = FoundGreen::Absent;
        let mut rename = UseRename::None;
        let mut list = FoundGreen::Absent;
        let mut is_star = Flag::Lowered;
        for child in schemas::green_children(tree) {
            match child {
                GreenChild::Node { green, .. } => {
                    let kind = schemas::raw_kind(green.0.kind().0);
                    if kind == SyntaxKind::PATH {
                        path_node = FoundGreen::Node(green);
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
        self.stack.push(UseWork::FinishTree(FinishTreeItem {
            list,
            rename,
            is_star,
            saved_len,
        }));
        if let FoundGreen::Node(path) = path_node {
            self.stack.push(UseWork::Path(path));
        }
    }

    /// Complete one `USE_TREE`, recording its binding or enqueuing its `USE_TREE_LIST` children.
    fn finish_tree(&mut self, item: FinishTreeItem<'ast>) {
        let FinishTreeItem {
            list,
            rename,
            is_star,
            saved_len,
        } = item;
        if !self.segs.is_empty()
            && (self.prefix.0.is_empty()
                || !matches!(self.segs.as_slice(), [only] if only.0 == SELF_SEGMENT))
        {
            for seg in &self.segs {
                if !self.prefix.0.is_empty() {
                    self.prefix.0.push_str(PATH_SEPARATOR);
                }
                self.prefix.0.push_str(seg.0);
            }
        }
        if let FoundGreen::Node(list_node) = list {
            self.stack.push(UseWork::RestorePrefix(saved_len));
            let base = self.stack.len();
            for child in schemas::green_children(list_node) {
                if let GreenChild::Node { green, .. } = child
                    && schemas::raw_kind(green.0.kind().0) == SyntaxKind::USE_TREE
                {
                    self.stack.push(UseWork::Tree(green));
                }
            }
            if let Some(added) = self.stack.get_mut(base..) {
                added.reverse();
            }
            return;
        }
        if is_star == Flag::Lowered && !self.prefix.0.is_empty() {
            match rename {
                UseRename::Discard => {}
                UseRename::Alias { name, .. } => {
                    drop(self.scope.values.insert(
                        BindingKey(Box::from(name.0)),
                        RaBinding::Use(QualifiedText(Box::from(self.prefix.0.as_str()))),
                    ));
                    drop(self.scope.types.insert(
                        BindingKey(Box::from(name.0)),
                        RaBinding::Use(QualifiedText(Box::from(self.prefix.0.as_str()))),
                    ));
                }
                UseRename::None => {
                    let local_str = self
                        .prefix
                        .0
                        .rsplit(PATH_SEPARATOR)
                        .next()
                        .unwrap_or(self.prefix.0.as_str());
                    drop(self.scope.values.insert(
                        BindingKey(Box::from(local_str)),
                        RaBinding::Use(QualifiedText(Box::from(self.prefix.0.as_str()))),
                    ));
                    drop(self.scope.types.insert(
                        BindingKey(Box::from(local_str)),
                        RaBinding::Use(QualifiedText(Box::from(self.prefix.0.as_str()))),
                    ));
                }
            }
        }
        self.prefix.0.truncate(saved_len.0);
        if self.prefix.0.capacity() > 512_usize && self.prefix.0.is_empty() {
            self.prefix.0.shrink_to(512_usize);
        }
    }

    /// Flatten all enqueued `USE` roots in one unified worklist.
    fn drain(&mut self) {
        while let Some(work) = self.stack.pop() {
            match work {
                UseWork::UseStmt(use_node) => self.push_use_stmt(use_node),
                UseWork::Tree(tree) => self.enter_tree(tree),
                UseWork::Path(path) => self.expand_path(path),
                UseWork::PathSeg(seg) => self.push_path_segment(seg),
                UseWork::FinishTree(item) => self.finish_tree(item),
                UseWork::RestorePrefix(saved_len) => {
                    self.prefix.0.truncate(saved_len.0);
                    if self.prefix.0.capacity() > 512_usize && self.prefix.0.is_empty() {
                        self.prefix.0.shrink_to(512_usize);
                    }
                }
            }
        }
    }
}

/// Pre-collect direct `USE` imports and item declarations inside a Rust module or statement list.
pub(super) fn precollect_container_bindings(container: GreenView<'_>, scopes: &mut [RaScope]) {
    let Some(scope) = scopes.last_mut() else {
        return;
    };
    let mut use_stmts = Vec::with_capacity(4_usize);
    for child in schemas::green_children(container) {
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        let kind = schemas::raw_kind(green.0.kind().0);
        if kind == SyntaxKind::USE {
            use_stmts.push(green);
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
    if !use_stmts.is_empty() {
        let mut collector = UseTreeCollector {
            scope,
            prefix: UsePrefix(String::with_capacity(64_usize)),
            segs: Vec::with_capacity(8_usize),
            stack: Vec::with_capacity(use_stmts.len().saturating_mul(2_usize)),
        };
        for use_stmt in use_stmts.into_iter().rev() {
            collector.stack.push(UseWork::UseStmt(use_stmt));
        }
        collector.drain();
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
pub(super) fn bind_ra_pat(root: GreenView<'_>, scopes: &mut [RaScope]) {
    let Some(scope) = scopes.last_mut() else {
        return;
    };
    if schemas::raw_kind(root.0.kind().0) == SyntaxKind::IDENT_PAT
        && let DirectName::Present { name, .. } = syn::direct_name_info(root, Offset::from(0_u32))
    {
        drop(
            scope
                .values
                .insert(BindingKey(name.0.into()), RaBinding::Local),
        );
    }
    let mut stack = vec![schemas::green_children(root)];
    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        let GreenChild::Node { green, .. } = child else {
            continue;
        };
        let kind = schemas::raw_kind(green.0.kind().0);
        if is_bindable_pat_node(kind) == Flag::Raised {
            if kind == SyntaxKind::IDENT_PAT
                && let DirectName::Present { name, .. } =
                    syn::direct_name_info(green, Offset::from(0_u32))
            {
                drop(
                    scope
                        .values
                        .insert(BindingKey(name.0.into()), RaBinding::Local),
                );
            }
            stack.push(schemas::green_children(green));
        }
    }
}

/// Resolve a Rust `PATH_EXPR` or `PATH_TYPE` node through active lexical scopes.
pub(super) fn resolve_ra_path_expr(
    green: GreenView<'_>,
    scopes: &[RaScope],
    ns: RaNamespace,
) -> ResolvedPath {
    let mut found = FoundGreen::Absent;
    for child in green.0.children() {
        if let NodeOrToken::Node(node) = child
            && schemas::raw_kind(node.kind().0) == SyntaxKind::PATH
        {
            found = FoundGreen::Node(GreenView(node));
            break;
        }
    }
    match found {
        FoundGreen::Node(path_node) => resolve_ra_path(path_node, scopes, ns),
        FoundGreen::Absent => ResolvedPath::Absent,
    }
}

/// Resolve a Rust `PATH` node through active lexical scopes.
pub(super) fn resolve_ra_path(
    path_node: GreenView<'_>,
    scopes: &[RaScope],
    ns: RaNamespace,
) -> ResolvedPath {
    let mut segs = Vec::with_capacity(4_usize);
    let mut stack = vec![schemas::green_children(path_node)];
    while let Some(iter) = stack.last_mut() {
        let Some(child) = iter.next() else {
            drop(stack.pop());
            continue;
        };
        match child {
            GreenChild::Node { green, .. } => {
                let kind = schemas::raw_kind(green.0.kind().0);
                if matches!(
                    kind,
                    SyntaxKind::PATH | SyntaxKind::PATH_SEGMENT | SyntaxKind::NAME_REF
                ) {
                    stack.push(schemas::green_children(green));
                }
            }
            GreenChild::Token { kind, text, .. } => {
                if matches!(
                    kind,
                    SyntaxKind::IDENT
                        | SyntaxKind::SELF_KW
                        | SyntaxKind::SUPER_KW
                        | SyntaxKind::CRATE_KW
                ) {
                    segs.push(text);
                }
            }
        }
    }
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
