//! O(log N) span-guided declaration locator and `BindingKind` resolver over `Scoping` + cached children.

use super::super::constants::{
    CATCH, CLASS, ENUM, FUNCTION, IMPORT, IMPORT_EQUALS, INTERFACE, KW_CONST, KW_LET, KW_USING,
    KW_VAR, NAMESPACE, PARAMETER, TYPE, VARIABLE,
};
use super::super::schemas;
use super::super::types::{
    HopDepth, OxcFactMiss, OxcKind, OxcNode, OxcResolvedTarget, ResolveCtx, SemanticEdgeQuery,
    SourceText, SymbolLookup,
};
use super::imports::{
    self as import_pass, ImportBindings, ImportExportName, ImportNameLookup, ImportNext,
    ImportSymbolMatch, LocalImportName,
};
use super::semantics;
use super::semantics_child_index::ChildIndex;
use crate::domain::fields::types::Field;
use core::cell::OnceCell;
use oxc_ast::AstKind;
use oxc_ast::ast::{BindingPattern, Program, TSModuleDeclarationName};
use oxc_semantic::{Scoping, SymbolFlags, SymbolId};
use oxc_span::GetSpan as _;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SemanticEdge};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Start offset into `LocateCache::ancestors_arena`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct AncestorStart(u32);

/// Ancestor slice length stored in `LocateCache::ancestors_arena`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct AncestorLen(u32);

/// Descent depth measured in ancestor steps from root.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct AncestorDepth(usize);

/// Static `BindingKind` label text returned without heap allocation.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(in super::super) struct BindingKindLabel(pub &'static str);

/// Bounded retained capacity for the reusable alias-chain resolution path buffer.
const RESOLVE_PATH_RETAIN_CAP: usize = 64_usize;

/// Cached outcome of resolving one `SymbolId` to its canonical `ESTree` declaration node.
#[derive(Clone, Copy)]
enum CachedLocate<'ast> {
    /// Target span does not map to a tree `OxcNode`.
    Absent,
    /// Target `OxcNode` resolved without storing its ancestor chain.
    NodeOnly(OxcNode<'ast>),
    /// Target `OxcNode` and its ancestor slice `(start, len)` inside `LocateCache::ancestors_arena`.
    WithAncestors {
        /// Resolved canonical `ESTree` declaration node.
        node: OxcNode<'ast>,
        /// Start offset into `LocateCache::ancestors_arena`.
        start: AncestorStart,
        /// Number of ancestor nodes stored at `start..start + len`.
        len: AncestorLen,
    },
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

/// Cached file-wide scan result for the `using` declaration keyword.
#[derive(Clone, Copy)]
enum UsingScanState {
    /// Not yet checked against the current file source.
    Unchecked,
    /// Confirmed absent from the file source.
    Absent,
    /// Keyword bytes `"using"` appear in the file source.
    Present,
}

/// Per-file cache and per-parent projected child index for O(log N) span descent.
pub(in super::super) struct LocateCache<'ast> {
    /// Memoized `SymbolId -> CachedLocate` entries for the current file.
    entries: FxHashMap<SymbolId, CachedLocate<'ast>>,
    /// Flat contiguous arena storing cached ancestor chains without per-symbol `Box` allocations.
    ancestors_arena: Vec<OxcNode<'ast>>,
    /// Memoized `SymbolId -> InitResolutionState` for O(N) total alias-chain resolution across all suffixes.
    init_targets: FxHashMap<SymbolId, InitResolutionState<'ast>>,
    /// Reusable stack of symbols along the active initializer-chain walk.
    resolve_path: Vec<SymbolId>,
    /// Memoized sorted projected children per visited parent.
    child_index: ChildIndex<'ast>,
    /// Lazily cached presence of `"using"` in the file source to skip AST descent for `const`.
    has_using: UsingScanState,
}

impl LocateCache<'_> {
    /// Allocate an empty per-file span-descent cache.
    pub(in super::super) fn empty() -> Self {
        Self {
            entries: FxHashMap::with_hasher(FxBuildHasher),
            ancestors_arena: Vec::new(),
            init_targets: FxHashMap::with_hasher(FxBuildHasher),
            resolve_path: Vec::new(),
            child_index: ChildIndex::empty(),
            has_using: UsingScanState::Unchecked,
        }
    }

    /// Clear `SymbolId`-keyed caches when transitioning to a lazily constructed full `Semantic` model.
    pub(in super::super) fn clear_symbol_caches(&mut self) {
        self.entries.clear();
        self.entries.shrink_to(0);
        self.ancestors_arena.clear();
        self.ancestors_arena.shrink_to(0);
        self.init_targets.clear();
        self.init_targets.shrink_to(0);
        self.resolve_path.clear();
        if self.resolve_path.capacity() > RESOLVE_PATH_RETAIN_CAP {
            self.resolve_path.shrink_to(RESOLVE_PATH_RETAIN_CAP);
        }
        self.resolve_path.shrink_to(0);
        self.has_using = UsingScanState::Unchecked;
    }

    /// Return `Flag::Raised` iff `"using"` appears anywhere in `source` (cached once per file).
    fn file_has_using(&mut self, source: SourceText<'_>) -> Flag {
        if matches!(self.has_using, UsingScanState::Unchecked) {
            self.has_using = if source.0.contains(KW_USING) {
                UsingScanState::Present
            } else {
                UsingScanState::Absent
            };
        }
        if matches!(self.has_using, UsingScanState::Present) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Deepest declaration owner discovered while descending toward a symbol's binding identifier span.
#[derive(Clone, Copy)]
enum DeclOwner<'ast> {
    /// No declaration owner encountered yet.
    Absent,
    /// Declaration node and its ancestor prefix length inside `path`.
    Found {
        /// Canonical `ESTree` declaration node.
        node: OxcNode<'ast>,
        /// Number of ancestors preceding `node` in the descent path.
        anc_len: AncestorDepth,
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
fn next_decl_owner<'ast>(
    scopes: &Scoping,
    target_sym: SymbolId,
    parent: OxcNode<'ast>,
    child: OxcNode<'ast>,
    parent_depth: AncestorDepth,
    best: DeclOwner<'ast>,
) -> DeclOwner<'ast> {
    if owns_symbol_by_identity(scopes, target_sym, child) == Flag::Raised {
        DeclOwner::Found {
            node: child,
            anc_len: AncestorDepth(parent_depth.0 + 1),
        }
    } else if child.field == FieldCode::from(Field::Id)
        && matches!(parent.kind, OxcKind::Native(AstKind::VariableDeclarator(_)))
    {
        DeclOwner::Found {
            node: parent,
            anc_len: parent_depth,
        }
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
        DeclOwner::Found {
            node: child,
            anc_len: AncestorDepth(parent_depth.0 + 1),
        }
    } else {
        best
    }
}

/// Extract a supported immutable initializer expression from a located declaration node.
fn extract_immutable_init(decl_node: OxcNode<'_>) -> Result<AstKind<'_>, OxcFactMiss> {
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

/// Enclosing declaration kind label discovered while descending toward a symbol's binding span.
enum DeclKindHint {
    /// No enclosing declaration node encountered yet.
    Absent,
    /// Deepest enclosing declaration kind label found so far.
    Label(BindingKindLabel),
}

/// Single-loop state machine unifying alias-chain resolution and span-guided declaration descent.
enum InitWalkStep<'ast> {
    /// Resolve the next identifier reference along the immutable alias chain.
    CheckIdent(AstKind<'ast>),
    /// Descend one level from `cur` to locate `sym`'s `VariableDeclarator` node.
    Descend {
        /// Symbol whose declaration is being located.
        sym: SymbolId,
        /// Byte span of `sym`'s binding identifier.
        target: ByteSpan,
        /// Current AST node during descent.
        cur: OxcNode<'ast>,
        /// Current depth from root.
        depth: AncestorDepth,
        /// Deepest declaration owner discovered so far.
        best: DeclOwner<'ast>,
    },
}

/// Transition returned by one alias-chain step in `LocateCache::resolve_target`.
enum InitStepTransition<'ast> {
    /// Advance to the next state-machine step.
    Continue(InitWalkStep<'ast>),
    /// Terminate the alias-chain walk with a final outcome.
    Finish(InitWalkOutcome<'ast>),
}

/// Terminal outcome of the unified alias-chain walk before committing memoized path entries.
enum InitWalkOutcome<'ast> {
    /// Chain failed (mutable, redeclared, cyclic, or unsupported initializer).
    Unresolved,
    /// Chain reached a terminal target node.
    Resolved(OxcResolvedTarget<'ast>),
}

impl<'ast> LocateCache<'ast> {
    /// Resolve and locate the canonical `ESTree` declaration node for `query.edge` using `Scoping` alone.
    pub(in super::super) fn resolve_and_locate_edge(
        &mut self,
        scopes: &Scoping,
        query: SemanticEdgeQuery<'ast>,
        kind: AstKind<'_>,
        ancestors: &mut Vec<OxcNode<'ast>>,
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
        if let Some(&hit) = self.entries.get(&target_sym) {
            match hit {
                CachedLocate::Absent => return NodeLookup::Absent,
                CachedLocate::NodeOnly(node) if query.track_ancestors == Flag::Lowered => {
                    return NodeLookup::Found(node);
                }
                CachedLocate::WithAncestors { node, start, len } => {
                    if query.track_ancestors == Flag::Raised
                        && let (Ok(lo), Ok(count)) =
                            (usize::try_from(start.0), usize::try_from(len.0))
                        && let Some(chain) = self.ancestors_arena.get(lo..lo.saturating_add(count))
                    {
                        ancestors.extend_from_slice(chain);
                    }
                    return NodeLookup::Found(node);
                }
                CachedLocate::NodeOnly(_) => {}
            }
        }
        let target = schemas::byte_span(scopes.symbol_span(target_sym));
        let anc_start = ancestors.len();
        let mut cur = query.root;
        let mut depth = AncestorDepth(0_usize);
        let mut best = DeclOwner::Absent;
        while let NodeLookup::Found(next) =
            self.child_index
                .find_containing_child(cur, query.source_len, target, target_sym)
        {
            if query.track_ancestors == Flag::Raised {
                ancestors.push(cur);
            }
            best = next_decl_owner(scopes, target_sym, cur, next, depth, best);
            if next.leaf == Flag::Raised {
                break;
            }
            cur = next;
            depth = AncestorDepth(depth.0 + 1);
        }
        let DeclOwner::Found { node, anc_len } = best else {
            ancestors.truncate(anc_start);
            self.entries.extend([(target_sym, CachedLocate::Absent)]);
            return NodeLookup::Absent;
        };
        let entry = if query.track_ancestors == Flag::Raised {
            ancestors.truncate(anc_start + anc_len.0);
            let arena_start = self.ancestors_arena.len();
            if let Some(chain) = ancestors.get(anc_start..) {
                self.ancestors_arena.extend_from_slice(chain);
            }
            let arena_len = self.ancestors_arena.len().saturating_sub(arena_start);
            if let (Ok(start_u32), Ok(len_u32)) =
                (u32::try_from(arena_start), u32::try_from(arena_len))
            {
                CachedLocate::WithAncestors {
                    node,
                    start: AncestorStart(start_u32),
                    len: AncestorLen(len_u32),
                }
            } else {
                self.ancestors_arena.truncate(arena_start);
                CachedLocate::NodeOnly(node)
            }
        } else {
            CachedLocate::NodeOnly(node)
        };
        self.entries.extend([(target_sym, entry)]);
        NodeLookup::Found(node)
    }

    /// Descend from `root` to `target` via cached children to identify the primary declaration kind.
    fn locate_decl_kind(
        &mut self,
        root: OxcNode<'ast>,
        source_len: Offset,
        target: ByteSpan,
        target_sym: SymbolId,
    ) -> DeclKindHint {
        let params_field = FieldCode::from(Field::Params);
        let mut cur = root;
        let mut best = DeclKindHint::Absent;
        loop {
            let NodeLookup::Found(next) = self
                .child_index
                .find_containing_child(cur, source_len, target, target_sym)
            else {
                return best;
            };
            if let OxcKind::Native(AstKind::VariableDeclarator(decl)) = next.kind {
                best = DeclKindHint::Label(BindingKindLabel(decl.kind.as_str()));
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
                best = DeclKindHint::Label(BindingKindLabel(PARAMETER));
            } else if matches!(next.kind, OxcKind::Native(AstKind::Function(_))) {
                best = DeclKindHint::Label(BindingKindLabel(FUNCTION));
            } else if matches!(next.kind, OxcKind::Native(AstKind::Class(_))) {
                best = DeclKindHint::Label(BindingKindLabel(CLASS));
            } else if matches!(next.kind, OxcKind::Native(AstKind::CatchClause(_))) {
                best = DeclKindHint::Label(BindingKindLabel(CATCH));
            } else if matches!(
                next.kind,
                OxcKind::Native(AstKind::ImportNamespaceSpecifier(_))
            ) {
                best = DeclKindHint::Label(BindingKindLabel(NAMESPACE));
            } else if matches!(
                next.kind,
                OxcKind::Native(AstKind::TSImportEqualsDeclaration(_))
            ) {
                best = DeclKindHint::Label(BindingKindLabel(IMPORT_EQUALS));
            } else {
                // Intermediate container: keep descending.
            }
            if next.leaf == Flag::Raised {
                return best;
            }
            cur = next;
        }
    }

    /// Mark every symbol on `self.resolve_path` as `InitResolutionState::Unresolved`.
    fn mark_path_unresolved(&mut self) {
        while let Some(path_sym) = self.resolve_path.pop() {
            self.init_targets
                .extend([(path_sym, InitResolutionState::Unresolved)]);
        }
    }

    /// Memoize `terminal` back across `self.resolve_path` and return the outer resolved target.
    fn commit_resolved_path(
        &mut self,
        terminal: OxcResolvedTarget<'ast>,
    ) -> OxcResolvedTarget<'ast> {
        let mut hops = terminal.depth.0;
        while let Some(path_sym) = self.resolve_path.pop() {
            hops = hops.saturating_add(1);
            self.init_targets.extend([(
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

    /// Advance from a located declaration owner `owner` for `sym` to the next initializer step.
    fn advance_decl_owner(
        &mut self,
        sym: SymbolId,
        owner: DeclOwner<'ast>,
    ) -> InitStepTransition<'ast> {
        let DeclOwner::Found { node, .. } = owner else {
            self.entries.extend([(sym, CachedLocate::Absent)]);
            self.init_targets
                .extend([(sym, InitResolutionState::Unresolved)]);
            return InitStepTransition::Finish(InitWalkOutcome::Unresolved);
        };
        self.entries.extend([(sym, CachedLocate::NodeOnly(node))]);
        let Ok(next_kind) = extract_immutable_init(node) else {
            self.init_targets
                .extend([(sym, InitResolutionState::Unresolved)]);
            return InitStepTransition::Finish(InitWalkOutcome::Unresolved);
        };
        self.init_targets
            .extend([(sym, InitResolutionState::Visiting)]);
        self.resolve_path.push(sym);
        InitStepTransition::Continue(InitWalkStep::CheckIdent(next_kind))
    }

    /// Resolve one `InitWalkStep::CheckIdent` step, either terminating, descending, or advancing.
    fn step_check_ident(
        &mut self,
        ctx: ResolveCtx<'_, 'ast>,
        cur_kind: AstKind<'ast>,
    ) -> InitStepTransition<'ast> {
        let scopes = ctx.scopes;
        let AstKind::IdentifierReference(ident) = cur_kind else {
            return InitStepTransition::Finish(InitWalkOutcome::Resolved(OxcResolvedTarget {
                target: cur_kind,
                depth: HopDepth(0),
            }));
        };
        let Some(ref_id) = ident.reference_id.get() else {
            return InitStepTransition::Finish(InitWalkOutcome::Unresolved);
        };
        let Some(sym) = scopes.get_reference(ref_id).symbol_id() else {
            return InitStepTransition::Finish(InitWalkOutcome::Resolved(OxcResolvedTarget {
                target: cur_kind,
                depth: HopDepth(0),
            }));
        };
        if let Some(&state) = self.init_targets.get(&sym) {
            return InitStepTransition::Finish(match state {
                InitResolutionState::Resolved(resolved) => InitWalkOutcome::Resolved(resolved),
                InitResolutionState::Visiting | InitResolutionState::Unresolved => {
                    InitWalkOutcome::Unresolved
                }
            });
        }
        if !scopes.symbol_flags(sym).is_variable()
            || !scopes.symbol_redeclarations(sym).is_empty()
            || scopes.symbol_is_mutated(sym)
        {
            self.init_targets
                .extend([(sym, InitResolutionState::Unresolved)]);
            return InitStepTransition::Finish(InitWalkOutcome::Unresolved);
        }
        if let Some(hit) = self.entries.get(&sym) {
            let decl_node = match hit {
                CachedLocate::Absent => {
                    self.init_targets
                        .extend([(sym, InitResolutionState::Unresolved)]);
                    return InitStepTransition::Finish(InitWalkOutcome::Unresolved);
                }
                CachedLocate::NodeOnly(node) | CachedLocate::WithAncestors { node, .. } => *node,
            };
            let Ok(next_kind) = extract_immutable_init(decl_node) else {
                self.init_targets
                    .extend([(sym, InitResolutionState::Unresolved)]);
                return InitStepTransition::Finish(InitWalkOutcome::Unresolved);
            };
            self.init_targets
                .extend([(sym, InitResolutionState::Visiting)]);
            self.resolve_path.push(sym);
            InitStepTransition::Continue(InitWalkStep::CheckIdent(next_kind))
        } else {
            InitStepTransition::Continue(InitWalkStep::Descend {
                sym,
                target: schemas::byte_span(scopes.symbol_span(sym)),
                cur: ctx.root,
                depth: AncestorDepth(0),
                best: DeclOwner::Absent,
            })
        }
    }

    /// Resolve an immutable `const`/unmutated variable initializer chain in amortized O(1) per symbol.
    pub(super) fn resolve_target(
        &mut self,
        ctx: ResolveCtx<'_, 'ast>,
        kind: AstKind<'ast>,
    ) -> Result<OxcResolvedTarget<'ast>, OxcFactMiss> {
        self.resolve_path.clear();
        if self.resolve_path.capacity() > RESOLVE_PATH_RETAIN_CAP {
            self.resolve_path.shrink_to(RESOLVE_PATH_RETAIN_CAP);
        }
        let mut step = InitWalkStep::CheckIdent(kind);
        let outcome = loop {
            let transition = match step {
                InitWalkStep::CheckIdent(cur_kind) => self.step_check_ident(ctx, cur_kind),
                InitWalkStep::Descend {
                    sym,
                    target,
                    cur,
                    depth,
                    best,
                } => {
                    if let NodeLookup::Found(next) =
                        self.child_index
                            .find_containing_child(cur, ctx.source_len, target, sym)
                    {
                        let updated = next_decl_owner(ctx.scopes, sym, cur, next, depth, best);
                        if next.leaf == Flag::Lowered {
                            InitStepTransition::Continue(InitWalkStep::Descend {
                                sym,
                                target,
                                cur: next,
                                depth: AncestorDepth(depth.0 + 1),
                                best: updated,
                            })
                        } else {
                            self.advance_decl_owner(sym, updated)
                        }
                    } else {
                        self.advance_decl_owner(sym, best)
                    }
                }
            };
            match transition {
                InitStepTransition::Continue(next_step) => step = next_step,
                InitStepTransition::Finish(done) => break done,
            }
        };
        match outcome {
            InitWalkOutcome::Unresolved => {
                self.mark_path_unresolved();
                Err(OxcFactMiss::Binding)
            }
            InitWalkOutcome::Resolved(resolved) => Ok(self.commit_resolved_path(resolved)),
        }
    }
}

/// Resolve an immutable `const`/unmutated variable initializer chain in amortized O(1) per symbol.
pub(in super::super) fn resolve_target_from_scoping<'ast>(
    ctx: ResolveCtx<'_, 'ast>,
    kind: AstKind<'ast>,
    cache: &mut LocateCache<'ast>,
) -> Result<OxcResolvedTarget<'ast>, OxcFactMiss> {
    cache.resolve_target(ctx, kind)
}

/// Read-only file context for `scoping_binding_kind_str` without introducing a module cycle.
#[derive(Clone, Copy)]
pub(in super::super) struct BindingKindCtx<'a, 'ast> {
    /// Precomputed root `OxcNode`.
    pub root: OxcNode<'ast>,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Parsed Oxc program root.
    pub program: &'ast Program<'ast>,
    /// Lazy pure-AST ES import table.
    pub imports: &'a OnceCell<ImportBindings<'ast>>,
}

/// Non-variable symbol flags that override plain `const`/`var` declaration classification.
const NON_VAR_DECL_FLAGS: SymbolFlags = SymbolFlags::Function
    .union(SymbolFlags::Class)
    .union(SymbolFlags::Import)
    .union(SymbolFlags::Enum)
    .union(SymbolFlags::Interface)
    .union(SymbolFlags::Type);

/// Answer `SyntaxProperty::BindingKind` label as `BindingKindLabel` without building `AstNodes` or `CFG`.
pub(in super::super) fn scoping_binding_kind_str<'ast>(
    scopes: &Scoping,
    file: BindingKindCtx<'_, 'ast>,
    kind: AstKind<'_>,
    cache: &mut LocateCache<'ast>,
) -> Result<BindingKindLabel, OxcFactMiss> {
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
            let table = file
                .imports
                .get_or_init(|| import_pass::collect_imports(file.program));
            let matched = match import_pass::lookup_import_name(
                table,
                LocalImportName(scopes.symbol_name(sym)),
            ) {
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
        && !flags.is_catch_variable()
        && !flags.contains(SymbolFlags::ConstVariable)
    {
        KW_LET
    } else if flags.contains(SymbolFlags::BlockScopedVariable)
        && !flags.is_catch_variable()
        && cache.file_has_using(file.source) == Flag::Lowered
        && !flags.intersects(NON_VAR_DECL_FLAGS)
    {
        KW_CONST
    } else if flags.contains(SymbolFlags::FunctionScopedVariable)
        && !flags.intersects(NON_VAR_DECL_FLAGS)
        && scopes.scope_flags(scopes.symbol_scope_id(sym)).is_top()
    {
        KW_VAR
    } else {
        let target = schemas::byte_span(scopes.symbol_span(sym));
        match cache.locate_decl_kind(file.root, file.source_len, target, sym) {
            DeclKindHint::Label(found) => found.0,
            DeclKindHint::Absent => VARIABLE,
        }
    };
    Ok(BindingKindLabel(label))
}
