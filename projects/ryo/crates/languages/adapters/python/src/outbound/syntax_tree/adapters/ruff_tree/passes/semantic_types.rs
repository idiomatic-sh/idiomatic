//! Shared typed indices, raw records, and formatting helpers for Python semantic traversal.

use super::super::constants::BUILTIN_MODULE;
use super::super::types::{
    AnnotationOrigin, DeclKind, IdentSlice, QualifiedText, ScopeDepth, ScopeIdx, ScopedSpan,
    SpanKey,
};
use super::binding_target::BindingInit;
use ruff_python_ast::name::{QualifiedName, UnqualifiedName};
use ruff_python_ast::{Expr, Stmt};
use ruff_python_semantic::{
    BindingId, BindingKind, ScopeId, ScopeKind, SemanticModel, SemanticModelFlags, Snapshot,
};
use ruff_text_size::TextRange;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Closed optional semantic target anchor `(ScopedSpan)` for O(1) `declaration`/`shadowed` lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum SemanticAnchor {
    /// No target AST node exists for this semantic link.
    Absent,
    /// Resolved target AST node span within its owning parsed tree.
    Found(ScopedSpan),
}

/// Typed arena index corresponding to `ruff_python_semantic::BindingId::index()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct BindingIdx(pub(super) usize);

impl From<BindingId> for BindingIdx {
    fn from(id: BindingId) -> Self {
        Self(id.index())
    }
}

/// Raw non-negative counter used for per-binding read/write adjustments before finalization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RawCount(pub(super) usize);

/// Nesting depth inside branching control-flow statements (`if`/`for`/`while`/`try`/`match`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct BranchDepth(pub(super) usize);

/// Raw resolution recorded during AST traversal before symbol-chain finalization.
#[derive(Clone, Copy)]
pub(super) enum OccResolution {
    /// Resolved to a concrete `BindingId` in `SemanticModel::bindings`.
    Binding(BindingId),
    /// Resolved to a Python builtin.
    Builtin,
    /// Resolved to an explicit `global` name without a static module binding.
    ExternalGlobal,
    /// Unbound name.
    Unbound,
}

/// Raw binding occurrence captured during traversal.
#[derive(Clone, Copy)]
pub(super) struct RecordedOcc {
    /// Raw resolution outcome.
    pub(super) resolution: OccResolution,
    /// Access mode at this AST node.
    pub(super) access: BindingAccess,
    /// Raised when `BindingReads` should report site-specific reads instead of symbol total.
    pub(super) use_site_reads: Flag,
}

/// Sibling-branch reaching-definition link (`newer` shadows `older` across non-dominating branches).
#[derive(Clone, Copy)]
pub(super) struct BranchAlias {
    /// Earlier branch binding that still reaches after the join.
    pub(super) older: BindingId,
    /// Later sibling-branch binding that shadowed `older` in the scope map.
    pub(super) newer: BindingId,
}

/// Complete raw semantic analysis output handed to `semantic::finalize`.
pub(super) struct DriverOutput<'ast> {
    /// Populated Astral `SemanticModel` arenas.
    pub(super) semantic: SemanticModel<'ast>,
    /// Recorded binding occurrences keyed by `ScopedSpan`.
    pub(super) occurrences: FxHashMap<ScopedSpan, RecordedOcc>,
    /// Deterministic insertion order of unique keys in `occurrences`.
    pub(super) occurrence_keys: Vec<ScopedSpan>,
    /// Owning lexical scope ordinal keyed by `ScopedSpan`.
    pub(super) node_scopes: FxHashMap<ScopedSpan, ScopeIdx>,
    /// Resolved dotted qualified names keyed by `ScopedSpan`.
    pub(super) qualified: FxHashMap<ScopedSpan, QualifiedText>,
    /// Per-`BindingId` read count subtractions for pre-hoist outer reads reassigned to locals.
    pub(super) suppressed_reads: Vec<RawCount>,
    /// Per-`BindingId` extra read counts (e.g. decoded stringized annotations).
    pub(super) extra_reads: Vec<RawCount>,
    /// Per-`BindingId` extra write counts (`AugAssign`).
    pub(super) extra_writes: Vec<RawCount>,
    /// Proxy binding index -> target outer `BindingId` for `global`/`nonlocal` writes.
    pub(super) directive_targets: FxHashMap<BindingIdx, BindingId>,
    /// Binding index -> canonical AST node `ScopedSpan` for O(1) `declaration`/`shadowed` lookup.
    pub(super) binding_nodes: FxHashMap<BindingIdx, ScopedSpan>,
    /// Binding index -> captured RHS initializer for `SyntaxProperty::BindingTarget`.
    pub(super) binding_inits: FxHashMap<BindingIdx, BindingInit>,
    /// Sibling-branch reaching-definition links.
    pub(super) branch_aliases: Vec<BranchAlias>,
}

/// Deferred function body or lambda body queued for post-scope resolution.
pub(super) enum DeferredBody<'ast> {
    /// Deferred `def` / `async def` statement body.
    Function {
        /// Function body statements.
        body: &'ast [Stmt],
        /// Captured `SemanticModel` state at function scope entry.
        snapshot: Snapshot,
        /// Owning AST origin.
        origin: AnnotationOrigin,
    },
    /// Deferred `lambda` expression body.
    Lambda {
        /// Lambda body expression.
        body: &'ast Expr,
        /// Captured `SemanticModel` state at lambda scope entry.
        snapshot: Snapshot,
        /// Owning AST origin.
        origin: AnnotationOrigin,
    },
}

/// Scope-lookup policy for deferred PEP 563 / `.pyi` annotations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeferredScopePolicy {
    /// Standard Python LEGB lookup.
    Standard,
    /// Deferred method annotation inside a class: prefer enclosing non-class user bindings over class-body bindings.
    MethodSkipClass,
}

/// Deferred expression (PEP 563 / `.pyi` annotation, PEP 484 stringized annotation, or PEP 695 RHS).
pub(super) struct DeferredExpr<'ast> {
    /// Expression AST to visit after enclosing declarations complete.
    pub(super) expr: &'ast Expr,
    /// Captured `SemanticModel` snapshot at the annotation/alias site.
    pub(super) snapshot: Snapshot,
    /// Owning AST origin (main file or parsed stringized annotation sub-AST).
    pub(super) origin: AnnotationOrigin,
    /// Semantic flags to activate while visiting this deferred expression.
    pub(super) extra_flags: SemanticModelFlags,
    /// Scope-lookup policy for this deferred expression.
    pub(super) scope_policy: DeferredScopePolicy,
}

/// Read recorded inside a function/lambda before local bindings finish, for `CPython` local hoisting.
pub(super) struct FunctionRead<'ast> {
    /// Scoped span of the read `ExprName`.
    pub(super) occ_key: ScopedSpan,
    /// Identifier text.
    pub(super) name: IdentSlice<'ast>,
    /// Previous outer `BindingId` whose read count must be subtracted if hoisted locally.
    pub(super) prev_outer: OptBinding,
    /// Enclosing attribute spans rooted at this `ExprName` whose `QualifiedName` must clear if hoisted.
    pub(super) attr_spans: Vec<ScopedSpan>,
}

/// Closed optional `BindingId` (zero bare `Option` in production structs).
#[derive(Clone, Copy)]
pub(super) enum OptBinding {
    /// No binding.
    None,
    /// Concrete `BindingId`.
    Some(BindingId),
}

/// Classification of an active `global`/`nonlocal` directive in the current scope.
#[derive(Clone, Copy)]
pub(super) enum DirectiveLookup {
    /// No `global` or `nonlocal` directive for this name in the current scope.
    Local,
    /// `global name` pointing to an existing module binding (or `OptBinding::None` if external).
    Global(OptBinding),
    /// `nonlocal name` pointing to an enclosing binding `BindingId`.
    Nonlocal(BindingId),
}

/// Construct a `ScopedSpan` key from an AST origin and `TextRange`.
pub(super) fn scoped_span(origin: AnnotationOrigin, range: TextRange) -> ScopedSpan {
    ScopedSpan {
        origin,
        span: SpanKey::from(range),
    }
}

/// Convert a Ruff `TextRange` into a Ryo `ByteSpan`.
pub(super) fn span_of(range: TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
    }
}

/// Increment `vec[idx.0]` by 1, resizing lazily.
pub(super) fn bump_vec(vec: &mut Vec<RawCount>, idx: BindingIdx) {
    if vec.len() <= idx.0 {
        vec.resize(idx.0 + 1, RawCount(0));
    }
    if let Some(slot) = vec.get_mut(idx.0) {
        slot.0 = slot.0.saturating_add(1);
    }
}

/// Format a `QualifiedName` into Ryo's canonical dotted spelling (`builtins.*` for empty head).
pub(super) fn format_qualified_name(qname: &QualifiedName<'_>) -> QualifiedText {
    let segments = qname.segments();
    if let Some((first, rest)) = segments.split_first()
        && first.is_empty()
    {
        let len = BUILTIN_MODULE.len() + rest.iter().map(|part| part.len() + 1).sum::<usize>();
        let mut out = String::with_capacity(len);
        out.push_str(BUILTIN_MODULE);
        for part in rest {
            out.push('.');
            out.push_str(part);
        }
        return QualifiedText(out.into_boxed_str());
    }
    let len = segments.iter().map(|part| part.len() + 1).sum::<usize>();
    let mut out = String::with_capacity(len);
    for (idx, part) in segments.iter().enumerate() {
        if idx > 0 {
            out.push('.');
        }
        out.push_str(part);
    }
    QualifiedText(out.into_boxed_str())
}

/// Format an `UnqualifiedName` rooted at an unshadowed Python builtin as `builtins.<segments>`.
pub(super) fn format_builtin_unqualified(unqual: &UnqualifiedName<'_>) -> QualifiedText {
    let segments = unqual.segments();
    let len = BUILTIN_MODULE.len() + segments.iter().map(|part| part.len() + 1).sum::<usize>();
    let mut out = String::with_capacity(len);
    out.push_str(BUILTIN_MODULE);
    for part in segments {
        out.push('.');
        out.push_str(part);
    }
    QualifiedText(out.into_boxed_str())
}

/// Map a `ruff_python_semantic::BindingKind` + owning `ScopeKind` onto Ryo's canonical `DeclKind`.
pub(super) fn map_decl_kind(
    kind: &BindingKind<'_>,
    is_deferred_type_alias: Flag,
    scope_kind: ScopeKind<'_>,
) -> DeclKind {
    if is_deferred_type_alias == Flag::Raised {
        return DeclKind::TypeAlias;
    }
    match kind {
        BindingKind::FunctionDefinition(_) => DeclKind::Function,
        BindingKind::ClassDefinition(_) => DeclKind::Class,
        BindingKind::Import(_)
        | BindingKind::SubmoduleImport(_)
        | BindingKind::FromImport(_)
        | BindingKind::FutureImport => DeclKind::Import,
        BindingKind::Annotation => DeclKind::Annotation,
        BindingKind::Argument => DeclKind::Parameter,
        BindingKind::TypeParam => DeclKind::TypeParam,
        BindingKind::BoundException => DeclKind::Exception,
        BindingKind::LoopVar => {
            if matches!(scope_kind, ScopeKind::Generator { .. }) {
                DeclKind::Comprehension
            } else {
                DeclKind::Loop
            }
        }
        BindingKind::Assignment
        | BindingKind::NamedExprAssignment
        | BindingKind::WithItemVar
        | BindingKind::Export(_)
        | BindingKind::Global(_)
        | BindingKind::Nonlocal(_, _)
        | BindingKind::Builtin
        | BindingKind::Deletion
        | BindingKind::UnboundException(_)
        | BindingKind::DunderClassCell => DeclKind::Variable,
    }
}

/// Mode selecting total references vs runtime value-load references for site read counts.
#[derive(Clone, Copy)]
pub(super) enum ReadCountMode {
    /// Count all resolved references (loads and deletions).
    AllReferences,
    /// Count only `ExprContext::Load` value reads (excluding `del` targets).
    ValueLoadsOnly,
}

/// Compute raw site-level read counts across bindings and propagate sibling-branch aliases.
pub(super) fn compute_site_reads(
    semantic: &SemanticModel<'_>,
    suppressed_reads: &[RawCount],
    extra_reads: &[RawCount],
    branch_aliases: &[BranchAlias],
    mode: ReadCountMode,
) -> Vec<RawCount> {
    let mut site_reads_raw: Vec<RawCount> = semantic
        .bindings
        .iter()
        .enumerate()
        .map(|(idx, binding)| {
            let base = match mode {
                ReadCountMode::AllReferences => binding.references.len(),
                ReadCountMode::ValueLoadsOnly => binding
                    .references
                    .iter()
                    .filter(|&&ref_id| semantic.reference(ref_id).is_load())
                    .count(),
            };
            let suppressed = suppressed_reads.get(idx).map_or(0, |count| count.0);
            let extra = extra_reads.get(idx).map_or(0, |count| count.0);
            RawCount(base.saturating_sub(suppressed) + extra)
        })
        .collect();
    for BranchAlias { older, newer } in branch_aliases.iter().rev() {
        let add = site_reads_raw
            .get(newer.index())
            .map_or(0, |count| count.0);
        if let Some(older_slot) = site_reads_raw.get_mut(older.index()) {
            older_slot.0 = older_slot.0.saturating_add(add);
        }
    }
    site_reads_raw
}

/// Compute lexical nesting depth for every scope in `semantic.scopes`.
pub(super) fn compute_scope_depths(semantic: &SemanticModel<'_>) -> Vec<ScopeDepth> {
    let scope_count = semantic.scopes.len();
    let mut scope_depths = vec![ScopeDepth(0); scope_count];
    for (idx, slot) in scope_depths.iter_mut().enumerate().skip(1) {
        let sid = ScopeId::from_u32(u32::try_from(idx).unwrap_or(0));
        let depth = semantic.scopes.ancestor_ids(sid).count().saturating_sub(1);
        *slot = ScopeDepth(i64::try_from(depth).unwrap_or(0));
    }
    scope_depths
}

/// Find the nearest enclosing-scope lexical binding shadowed by `name` in `scope_id`.
pub(super) fn find_shadowed_enclosing(
    semantic: &SemanticModel<'_>,
    scope_id: ScopeId,
    name: IdentSlice<'_>,
) -> OptBinding {
    for anc_id in semantic.scopes.ancestor_ids(scope_id).skip(1) {
        let Some(anc) = semantic.scopes.get(anc_id) else {
            continue;
        };
        if anc.kind.is_class() {
            continue;
        }
        if let Some(head_bid) = anc.get(name.0) {
            for bid in anc.shadowed_bindings(head_bid) {
                if !matches!(
                    semantic.binding(bid).kind,
                    BindingKind::Builtin
                        | BindingKind::Deletion
                        | BindingKind::UnboundException(_)
                        | BindingKind::Global(_)
                        | BindingKind::Nonlocal(_, _)
                ) {
                    return OptBinding::Some(bid);
                }
            }
        }
    }
    OptBinding::None
}

/// Whether a `BindingKind` represents a concrete lexical declaration/write site.
pub(super) const fn is_decl_binding(kind: &BindingKind<'_>) -> Flag {
    match kind {
        BindingKind::Builtin
        | BindingKind::Deletion
        | BindingKind::UnboundException(_)
        | BindingKind::Global(_)
        | BindingKind::Nonlocal(_, _)
        | BindingKind::DunderClassCell => Flag::Lowered,
        BindingKind::Annotation
        | BindingKind::Argument
        | BindingKind::NamedExprAssignment
        | BindingKind::Assignment
        | BindingKind::TypeParam
        | BindingKind::LoopVar
        | BindingKind::WithItemVar
        | BindingKind::ClassDefinition(_)
        | BindingKind::FunctionDefinition(_)
        | BindingKind::Export(_)
        | BindingKind::FutureImport
        | BindingKind::Import(_)
        | BindingKind::FromImport(_)
        | BindingKind::SubmoduleImport(_)
        | BindingKind::BoundException => Flag::Raised,
    }
}
