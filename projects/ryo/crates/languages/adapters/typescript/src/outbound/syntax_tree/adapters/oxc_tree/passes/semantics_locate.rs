//! O(log N) span-guided declaration locator and `BindingKind` resolver over `Scoping` + cached children.

use super::super::constants::{
    CATCH, CLASS, ENUM, FUNCTION, IMPORT, IMPORT_EQUALS, INTERFACE, NAMESPACE, PARAMETER, TYPE,
    VARIABLE,
};
use super::super::schemas;
use super::super::types::{
    HopDepth, ImportTable, OxcFactMiss, OxcKind, OxcNode, OxcResolvedTarget, ResolveCtx,
    SemanticEdgeQuery, SymbolLookup,
};
use super::imports::{
    self as import_pass, ImportExportName, ImportNameLookup, ImportNext, ImportSymbolMatch,
};
use super::{children, semantics};
use crate::domain::fields::types::Field;
use core::cell::OnceCell;
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::ast::{BindingPattern, Program, TSModuleDeclarationName};
use oxc_ast::{AstKind, AstType};
use oxc_semantic::{Scoping, SymbolFlags, SymbolId};
use oxc_span::{GetSpan as _, Span};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SemanticEdge};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Cached outcome of resolving one `SymbolId` to its canonical `ESTree` declaration node.
enum CachedLocate<'ast> {
    /// Target span does not map to a tree `OxcNode`.
    Absent,
    /// Target `OxcNode` resolved without storing its ancestor chain.
    NodeOnly(OxcNode<'ast>),
    /// Target `OxcNode` and its full ancestor chain from root.
    WithAncestors(OxcNode<'ast>, Box<[OxcNode<'ast>]>),
}

/// Unique hashable identity of a parent `OxcNode` for caching projected child slices.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ParentCacheKey {
    /// Native Oxc arena node `(AstType, Address)`.
    Native(AstType, Address),
    /// Synthetic `TSParameterProperty` wrapping a `FormalParameter`.
    ParameterProperty(Span),
    /// Synthetic `AssignmentPattern` wrapping a defaulted `FormalParameter`.
    ParameterDefault(Span),
    /// Synthetic `AssignmentPattern` wrapping a shorthand destructuring default.
    AssignTargetDefault(Span),
    /// Annotated `FormalParameter` carrying inline decorators.
    AnnotatedParam(Span),
    /// Annotated `FormalParameter` whose decorators sit on an outer wrapper.
    AnnotatedParamBare(Span),
    /// Annotated `FormalParameterRest`.
    AnnotatedRest(Span),
    /// Annotated `CatchParameter`.
    AnnotatedCatch(Span),
    /// Annotated `VariableDeclarator` binding.
    AnnotatedVarDecl(Span),
    /// Synthetic identifier (`import`/`meta`, `new`/`target`, `global`).
    SyntheticIdentifier(Span),
}

/// Extract a stable collision-free `ParentCacheKey` for `node`.
#[inline]
fn parent_cache_key(node: OxcNode<'_>) -> ParentCacheKey {
    match node.kind {
        OxcKind::Native(kind) => ParentCacheKey::Native(kind.ty(), kind.address()),
        OxcKind::ParameterProperty(param) => ParentCacheKey::ParameterProperty(param.span),
        OxcKind::ParameterDefault(param) => ParentCacheKey::ParameterDefault(param.span),
        OxcKind::AssignTargetDefault(prop) => ParentCacheKey::AssignTargetDefault(prop.span),
        OxcKind::AnnotatedParam(param) => ParentCacheKey::AnnotatedParam(param.span),
        OxcKind::AnnotatedParamBare(param) => ParentCacheKey::AnnotatedParamBare(param.span),
        OxcKind::AnnotatedRest(rest) => ParentCacheKey::AnnotatedRest(rest.span),
        OxcKind::AnnotatedCatch(catch) => ParentCacheKey::AnnotatedCatch(catch.span),
        OxcKind::AnnotatedVarDecl(decl) => ParentCacheKey::AnnotatedVarDecl(decl.span),
        OxcKind::SyntheticIdentifier(span) => ParentCacheKey::SyntheticIdentifier(span),
    }
}

/// Memoized resolution state for one `SymbolId` along an immutable variable initializer chain.
#[derive(Clone, Copy)]
enum InitResolutionState<'ast> {
    /// Currently on the active traversal stack (O(1) cycle detection).
    Visiting,
    /// Chain terminates at `target` in `depth` hops from this symbol's initializer.
    Resolved(OxcResolvedTarget<'ast>),
    /// Symbol is mutable, redeclared, cyclic, non-variable, or has an unsupported initializer.
    Unresolved,
}

/// Per-file cache and per-parent projected child index for O(log N) span descent.
pub(in super::super) struct LocateCache<'ast> {
    /// Memoized `SymbolId -> CachedLocate` entries for the current file.
    entries: FxHashMap<SymbolId, CachedLocate<'ast>>,
    /// Memoized `SymbolId -> InitResolutionState` for O(N) total alias-chain resolution across all suffixes.
    init_targets: FxHashMap<SymbolId, InitResolutionState<'ast>>,
    /// Reusable stack of symbols along the active initializer-chain walk.
    resolve_path: Vec<SymbolId>,
    /// Memoized sorted projected children per visited parent (avoids O(N²) wide-node rematerialization).
    children_by_parent: FxHashMap<ParentCacheKey, Box<[OxcNode<'ast>]>>,
    /// Reusable direct-child scratch buffer used only on first visit of a parent node.
    kids: Vec<OxcNode<'ast>>,
}

impl LocateCache<'_> {
    /// Allocate an empty per-file span-descent cache.
    pub(in super::super) fn empty() -> Self {
        Self {
            entries: FxHashMap::default(),
            init_targets: FxHashMap::default(),
            resolve_path: Vec::new(),
            children_by_parent: FxHashMap::default(),
            kids: Vec::new(),
        }
    }

    /// Clear `SymbolId`-keyed caches when transitioning to a lazily constructed full `Semantic` model.
    pub(in super::super) fn clear_symbol_caches(&mut self) {
        self.entries.clear();
        self.entries.shrink_to(0);
        self.init_targets.clear();
        self.init_targets.shrink_to(0);
        self.resolve_path.clear();
        self.resolve_path.shrink_to(0);
    }
}

/// Borrow or lazily materialize and cache the sorted direct children of `parent`.
fn cached_children<'cache, 'ast>(
    parent: OxcNode<'ast>,
    source_len: Offset,
    cache: &'cache mut LocateCache<'ast>,
) -> &'cache [OxcNode<'ast>] {
    let key = parent_cache_key(parent);
    if !cache.children_by_parent.contains_key(&key) {
        cache.kids.clear();
        children::push_children(parent, source_len, &mut cache.kids);
        let mut sorted = Flag::Raised;
        let mut prev_start = Offset::from(0);
        for &child in &cache.kids {
            if child.span.start < prev_start {
                sorted = Flag::Lowered;
                break;
            }
            prev_start = child.span.start;
        }
        if sorted == Flag::Lowered && cache.kids.len() > 1 {
            cache.kids.sort_unstable_by_key(|child| {
                (child.span.start, core::cmp::Reverse(child.span.end))
            });
        }
        let boxed: Box<[OxcNode<'ast>]> = cache.kids.as_slice().into();
        drop(cache.children_by_parent.insert(key, boxed));
    }
    cache
        .children_by_parent
        .get(&key)
        .map_or(&[][..], Box::as_ref)
}

/// Find the direct child of `cur` containing `target` via binary search over cached sorted children.
///
/// When multiple equal-span children cover `target` (e.g. shorthand `ImportSpecifier` or `BindingProperty`),
/// prefers a child carrying `BindingIdentifier` matching `target_sym`.
fn find_containing_child<'ast>(
    cur: OxcNode<'ast>,
    source_len: Offset,
    target: ByteSpan,
    target_sym: SymbolId,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<OxcNode<'ast>> {
    let kids = cached_children(cur, source_len, cache);
    let bound = kids.partition_point(|ch| ch.span.start <= target.start);
    let Some(last) = bound.checked_sub(1).and_then(|idx| kids.get(idx)) else {
        return NodeLookup::Absent;
    };
    let last_start = last.span.start;
    let mut best = NodeLookup::Absent;
    let mut idx = bound;
    while idx > 0 {
        idx -= 1;
        if let Some(&ch) = kids.get(idx) {
            if ch.span.start <= target.start && target.end <= ch.span.end {
                let exact_binding = matches!(
                    ch.kind,
                    OxcKind::Native(AstKind::BindingIdentifier(ident))
                        if ident.symbol_id.get() == Some(target_sym)
                );
                if exact_binding {
                    return NodeLookup::Found(ch);
                }
                if matches!(best, NodeLookup::Absent) {
                    best = NodeLookup::Found(ch);
                }
            }
            if ch.span.start < last_start {
                break;
            }
        }
    }
    best
}

/// Deepest declaration owner discovered while descending toward a symbol's binding identifier span.
enum DeclOwner<'ast> {
    /// No declaration owner encountered yet.
    Absent,
    /// Declaration node and its ancestor prefix length inside `path`.
    Found {
        /// Canonical `ESTree` declaration node.
        node: OxcNode<'ast>,
        /// Number of ancestors preceding `node` in the descent path.
        anc_len: usize,
    },
}

/// Whether `child` directly declares `target_sym` by native Oxc binding identity (not span containment alone).
fn owns_symbol_by_identity(scopes: &Scoping, target_sym: SymbolId, child: OxcNode<'_>) -> Flag {
    let matched = match child.kind {
        OxcKind::Native(AstKind::ImportSpecifier(spec)) => {
            spec.local.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::ImportDefaultSpecifier(spec)) => {
            spec.local.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::ImportNamespaceSpecifier(spec)) => {
            spec.local.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSImportEqualsDeclaration(decl)) => {
            decl.id.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSEnumDeclaration(decl)) => {
            decl.id.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSEnumMember(member)) => {
            scopes.symbol_span(target_sym) == member.id.span()
        }
        OxcKind::Native(AstKind::TSInterfaceDeclaration(decl)) => {
            decl.id.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSTypeAliasDeclaration(decl)) => {
            decl.id.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSTypeParameter(tp)) => {
            tp.name.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSMappedType(mapped)) => {
            mapped.key.symbol_id.get() == Some(target_sym)
        }
        OxcKind::Native(AstKind::TSModuleDeclaration(decl)) => matches!(
            &decl.id,
            TSModuleDeclarationName::Identifier(ident)
                if ident.symbol_id.get() == Some(target_sym)
        ),
        OxcKind::Native(AstKind::Function(func)) => func
            .id
            .as_ref()
            .is_some_and(|ident| ident.symbol_id.get() == Some(target_sym)),
        OxcKind::Native(AstKind::Class(class)) => class
            .id
            .as_ref()
            .is_some_and(|ident| ident.symbol_id.get() == Some(target_sym)),
        OxcKind::Native(_)
        | OxcKind::ParameterProperty(_)
        | OxcKind::ParameterDefault(_)
        | OxcKind::AssignTargetDefault(_)
        | OxcKind::AnnotatedParam(_)
        | OxcKind::AnnotatedParamBare(_)
        | OxcKind::AnnotatedRest(_)
        | OxcKind::AnnotatedCatch(_)
        | OxcKind::AnnotatedVarDecl(_)
        | OxcKind::SyntheticIdentifier(_) => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Classify whether `(parent, child)` establishes a canonical `ESTree` declaration owner for `target_sym`.
fn update_decl_owner<'ast>(
    scopes: &Scoping,
    target_sym: SymbolId,
    parent: OxcNode<'ast>,
    child: OxcNode<'ast>,
    parent_depth: usize,
    best: &mut DeclOwner<'ast>,
) {
    if owns_symbol_by_identity(scopes, target_sym, child) == Flag::Raised {
        *best = DeclOwner::Found {
            node: child,
            anc_len: parent_depth + 1,
        };
    } else if child.field == FieldCode::from(Field::Id)
        && matches!(parent.kind, OxcKind::Native(AstKind::VariableDeclarator(_)))
    {
        *best = DeclOwner::Found {
            node: parent,
            anc_len: parent_depth,
        };
    } else if (child.field == FieldCode::from(Field::Params)
        && matches!(
            parent.kind,
            OxcKind::Native(
                AstKind::Function(_)
                    | AstKind::ArrowFunctionExpression(_)
                    | AstKind::TSFunctionType(_)
                    | AstKind::TSConstructorType(_)
                    | AstKind::TSCallSignatureDeclaration(_)
                    | AstKind::TSMethodSignature(_)
                    | AstKind::TSConstructSignatureDeclaration(_)
            )
        ))
        || (child.field == FieldCode::from(Field::Param)
            && matches!(parent.kind, OxcKind::Native(AstKind::CatchClause(_))))
    {
        *best = DeclOwner::Found {
            node: child,
            anc_len: parent_depth + 1,
        };
    } else {
        // Intermediate container (block, pattern, default initializer, etc.).
    }
}

/// Resolve and locate the canonical `ESTree` declaration node for `query.edge` using `Scoping` alone.
pub(in super::super) fn resolve_and_locate_edge<'ast>(
    scopes: &Scoping,
    query: SemanticEdgeQuery<'ast>,
    kind: AstKind<'_>,
    ancestors: &mut Vec<OxcNode<'ast>>,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<OxcNode<'ast>> {
    let Ok(info) = semantics::symbol_access(scopes, kind) else {
        return NodeLookup::Absent;
    };
    let SymbolLookup::Bound(sym) = info.symbol else {
        return NodeLookup::Absent;
    };
    let target_sym = match query.edge {
        SemanticEdge::Declaration => sym,
        SemanticEdge::Shadowed => {
            let name = scopes.symbol_name(sym);
            let mut found = SymbolLookup::Unbound;
            for anc_scope in scopes.scope_ancestors(scopes.symbol_scope_id(sym)).skip(1) {
                if let Some(outer_sym) = scopes.get_binding(anc_scope, name.into()) {
                    found = SymbolLookup::Bound(outer_sym);
                    break;
                }
            }
            let SymbolLookup::Bound(outer_sym) = found else {
                return NodeLookup::Absent;
            };
            outer_sym
        }
    };
    if let Some(hit) = cache.entries.get(&target_sym) {
        match hit {
            CachedLocate::Absent => return NodeLookup::Absent,
            CachedLocate::NodeOnly(node) if query.track_ancestors == Flag::Lowered => {
                return NodeLookup::Found(*node);
            }
            CachedLocate::WithAncestors(node, chain) => {
                if query.track_ancestors == Flag::Raised {
                    ancestors.extend_from_slice(chain);
                }
                return NodeLookup::Found(*node);
            }
            CachedLocate::NodeOnly(_) => {}
        }
    }
    let target = schemas::byte_span(scopes.symbol_span(target_sym));
    let anc_start = ancestors.len();
    let mut cur = query.root;
    let mut depth = 0_usize;
    let mut best = DeclOwner::Absent;
    while let NodeLookup::Found(next) =
        find_containing_child(cur, query.source_len, target, target_sym, cache)
    {
        if query.track_ancestors == Flag::Raised {
            ancestors.push(cur);
        }
        update_decl_owner(scopes, target_sym, cur, next, depth, &mut best);
        if next.leaf == Flag::Raised {
            break;
        }
        cur = next;
        depth += 1;
    }
    let DeclOwner::Found { node, anc_len } = best else {
        ancestors.truncate(anc_start);
        drop(cache.entries.insert(target_sym, CachedLocate::Absent));
        return NodeLookup::Absent;
    };
    let entry = if query.track_ancestors == Flag::Raised {
        ancestors.truncate(anc_start + anc_len);
        CachedLocate::WithAncestors(node, ancestors.get(anc_start..).unwrap_or_default().into())
    } else {
        CachedLocate::NodeOnly(node)
    };
    drop(cache.entries.insert(target_sym, entry));
    NodeLookup::Found(node)
}

/// Enclosing declaration kind label discovered while descending toward a symbol's binding span.
enum DeclKindHint {
    /// No enclosing declaration node encountered yet.
    Absent,
    /// Deepest enclosing declaration kind label found so far.
    Label(&'static str),
}

/// Descend from `root` to `target` via cached children to identify the primary declaration kind.
fn locate_decl_kind<'ast>(
    root: OxcNode<'ast>,
    source_len: Offset,
    target: ByteSpan,
    target_sym: SymbolId,
    cache: &mut LocateCache<'ast>,
) -> DeclKindHint {
    let params_field = FieldCode::from(Field::Params);
    let mut cur = root;
    let mut best = DeclKindHint::Absent;
    loop {
        let NodeLookup::Found(next) =
            find_containing_child(cur, source_len, target, target_sym, cache)
        else {
            return best;
        };
        if let OxcKind::Native(AstKind::VariableDeclarator(decl)) = next.kind {
            best = DeclKindHint::Label(decl.kind.as_str());
        } else if matches!(
            next.kind,
            OxcKind::ParameterProperty(_)
                | OxcKind::ParameterDefault(_)
                | OxcKind::AnnotatedParam(_)
                | OxcKind::AnnotatedParamBare(_)
                | OxcKind::AnnotatedRest(_)
        ) || (next.field == params_field
            && matches!(
                cur.kind,
                OxcKind::Native(AstKind::Function(_) | AstKind::ArrowFunctionExpression(_))
            ))
        {
            best = DeclKindHint::Label(PARAMETER);
        } else if matches!(next.kind, OxcKind::Native(AstKind::Function(_))) {
            best = DeclKindHint::Label(FUNCTION);
        } else if matches!(next.kind, OxcKind::Native(AstKind::Class(_))) {
            best = DeclKindHint::Label(CLASS);
        } else if matches!(next.kind, OxcKind::Native(AstKind::CatchClause(_))) {
            best = DeclKindHint::Label(CATCH);
        } else if matches!(
            next.kind,
            OxcKind::Native(AstKind::ImportNamespaceSpecifier(_))
        ) {
            best = DeclKindHint::Label(NAMESPACE);
        } else if matches!(
            next.kind,
            OxcKind::Native(AstKind::TSImportEqualsDeclaration(_))
        ) {
            best = DeclKindHint::Label(IMPORT_EQUALS);
        } else {
            // Intermediate container: keep descending.
        }
        if next.leaf == Flag::Raised {
            return best;
        }
        cur = next;
    }
}

/// Locate the canonical `ESTree` declaration node for `target_sym` without recording ancestors.
fn locate_symbol_decl_node<'ast>(
    ctx: ResolveCtx<'_, 'ast>,
    target_sym: SymbolId,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<OxcNode<'ast>> {
    if let Some(hit) = cache.entries.get(&target_sym) {
        return match hit {
            CachedLocate::Absent => NodeLookup::Absent,
            CachedLocate::NodeOnly(node) | CachedLocate::WithAncestors(node, _) => {
                NodeLookup::Found(*node)
            }
        };
    }
    let target = schemas::byte_span(ctx.scopes.symbol_span(target_sym));
    let mut cur = ctx.root;
    let mut depth = 0_usize;
    let mut best = DeclOwner::Absent;
    while let NodeLookup::Found(next) =
        find_containing_child(cur, ctx.source_len, target, target_sym, cache)
    {
        update_decl_owner(ctx.scopes, target_sym, cur, next, depth, &mut best);
        if next.leaf == Flag::Raised {
            break;
        }
        cur = next;
        depth += 1;
    }
    let DeclOwner::Found { node, .. } = best else {
        drop(cache.entries.insert(target_sym, CachedLocate::Absent));
        return NodeLookup::Absent;
    };
    drop(
        cache
            .entries
            .insert(target_sym, CachedLocate::NodeOnly(node)),
    );
    NodeLookup::Found(node)
}

/// Extract the next supported immutable initializer step for `sym`, if any.
fn immutable_init_step<'ast>(
    ctx: ResolveCtx<'_, 'ast>,
    sym: SymbolId,
    cache: &mut LocateCache<'ast>,
) -> Result<AstKind<'ast>, OxcFactMiss> {
    let scopes = ctx.scopes;
    if !scopes.symbol_flags(sym).is_variable()
        || !scopes.symbol_redeclarations(sym).is_empty()
        || scopes.symbol_is_mutated(sym)
    {
        return Err(OxcFactMiss::Binding);
    }
    let NodeLookup::Found(decl_node) = locate_symbol_decl_node(ctx, sym, cache) else {
        return Err(OxcFactMiss::Binding);
    };
    let OxcKind::Native(AstKind::VariableDeclarator(decl)) = decl_node.kind else {
        return Err(OxcFactMiss::Binding);
    };
    if !matches!(decl.id, BindingPattern::BindingIdentifier(_)) {
        return Err(OxcFactMiss::Binding);
    }
    let init = decl.init.as_ref().ok_or(OxcFactMiss::Binding)?;
    let unwrapped = init.without_parentheses();
    if decl.span.end != unwrapped.span().end {
        return Err(OxcFactMiss::Binding);
    }
    let next_kind = AstKind::from_expression(unwrapped);
    if !matches!(
        next_kind,
        AstKind::IdentifierReference(_)
            | AstKind::NewExpression(_)
            | AstKind::CallExpression(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::TemplateLiteral(_)
    ) {
        return Err(OxcFactMiss::Binding);
    }
    Ok(next_kind)
}

/// Mark every symbol on `cache.resolve_path` as `InitResolutionState::Unresolved`.
fn mark_path_unresolved(cache: &mut LocateCache<'_>) {
    while let Some(path_sym) = cache.resolve_path.pop() {
        cache
            .init_targets
            .extend([(path_sym, InitResolutionState::Unresolved)]);
    }
}

/// Memoize `terminal` back across `cache.resolve_path` and return the outer resolved target.
fn commit_resolved_path<'ast>(
    cache: &mut LocateCache<'ast>,
    terminal: OxcResolvedTarget<'ast>,
) -> OxcResolvedTarget<'ast> {
    let mut hops = terminal.depth.0;
    while let Some(path_sym) = cache.resolve_path.pop() {
        hops = hops.saturating_add(1);
        cache.init_targets.extend([(
            path_sym,
            InitResolutionState::Resolved(OxcResolvedTarget {
                target: terminal.target,
                depth: HopDepth(hops),
            }),
        )]);
    }
    OxcResolvedTarget {
        target: terminal.target,
        depth: HopDepth(hops),
    }
}

/// Resolve an immutable `const`/unmutated variable initializer chain in amortized O(1) per symbol.
pub(in super::super) fn resolve_target_from_scoping<'ast>(
    ctx: ResolveCtx<'_, 'ast>,
    mut kind: AstKind<'ast>,
    cache: &mut LocateCache<'ast>,
) -> Result<OxcResolvedTarget<'ast>, OxcFactMiss> {
    let scopes = ctx.scopes;
    cache.resolve_path.clear();
    while let AstKind::IdentifierReference(ident) = kind {
        let Some(ref_id) = ident.reference_id.get() else {
            mark_path_unresolved(cache);
            return Err(OxcFactMiss::Binding);
        };
        let Some(sym) = scopes.get_reference(ref_id).symbol_id() else {
            break;
        };
        if let Some(&state) = cache.init_targets.get(&sym) {
            return match state {
                InitResolutionState::Resolved(resolved) => {
                    Ok(commit_resolved_path(cache, resolved))
                }
                InitResolutionState::Visiting | InitResolutionState::Unresolved => {
                    mark_path_unresolved(cache);
                    Err(OxcFactMiss::Binding)
                }
            };
        }
        let Ok(next_kind) = immutable_init_step(ctx, sym, cache) else {
            cache
                .init_targets
                .extend([(sym, InitResolutionState::Unresolved)]);
            mark_path_unresolved(cache);
            return Err(OxcFactMiss::Binding);
        };
        cache
            .init_targets
            .extend([(sym, InitResolutionState::Visiting)]);
        cache.resolve_path.push(sym);
        kind = next_kind;
    }
    Ok(commit_resolved_path(
        cache,
        OxcResolvedTarget {
            target: kind,
            depth: HopDepth(0),
        },
    ))
}

/// Answer `SyntaxProperty::BindingKind` from `Scoping` + lazy imports without building `AstNodes` or `CFG`.
pub(in super::super) fn scoping_binding_kind_fact<'ast>(
    scopes: &Scoping,
    root: OxcNode<'ast>,
    source_len: Offset,
    program: &'ast Program<'ast>,
    imports: &OnceCell<ImportTable<'ast>>,
    kind: AstKind<'_>,
    cache: &mut LocateCache<'ast>,
) -> Result<SyntaxValue, OxcFactMiss> {
    let info = semantics::symbol_access(scopes, kind)?;
    let SymbolLookup::Bound(sym) = info.symbol else {
        return Err(OxcFactMiss::Binding);
    };
    let flags = scopes.symbol_flags(sym);
    let label = if flags.is_catch_variable() && !flags.contains(SymbolFlags::FunctionScopedVariable)
    {
        CATCH
    } else if !flags.is_variable() {
        if flags.is_function() {
            FUNCTION
        } else if flags.is_import() {
            let table = imports.get_or_init(|| import_pass::collect_imports(program));
            let matched = match import_pass::lookup_import_name(table, scopes.symbol_name(sym)) {
                ImportNameLookup::Head(head) => {
                    import_pass::match_import_symbol(table, ImportNext::Index(head), sym)
                }
                ImportNameLookup::Absent => ImportSymbolMatch::Absent,
            };
            match matched {
                ImportSymbolMatch::Found(entry)
                    if matches!(entry.export, ImportExportName::Namespace) =>
                {
                    NAMESPACE
                }
                ImportSymbolMatch::Found(_) => IMPORT,
                ImportSymbolMatch::Absent => IMPORT_EQUALS,
            }
        } else if flags.is_class() {
            CLASS
        } else if flags.is_catch_variable() {
            CATCH
        } else if flags.is_enum() {
            ENUM
        } else if flags.is_interface() {
            INTERFACE
        } else if flags.is_type() {
            TYPE
        } else {
            VARIABLE
        }
    } else if flags.contains(SymbolFlags::BlockScopedVariable)
        && !flags.contains(SymbolFlags::ConstVariable)
        && !flags.is_catch_variable()
    {
        "let"
    } else if flags.contains(SymbolFlags::FunctionScopedVariable)
        && !flags.intersects(
            SymbolFlags::Function
                | SymbolFlags::Class
                | SymbolFlags::Import
                | SymbolFlags::Enum
                | SymbolFlags::Interface
                | SymbolFlags::Type,
        )
        && scopes.scope_flags(scopes.symbol_scope_id(sym)).is_top()
    {
        "var"
    } else {
        let target = schemas::byte_span(scopes.symbol_span(sym));
        match locate_decl_kind(root, source_len, target, sym, cache) {
            DeclKindHint::Label(found) => found,
            DeclKindHint::Absent => VARIABLE,
        }
    };
    Ok(SyntaxValue::Text(label.into()))
}
