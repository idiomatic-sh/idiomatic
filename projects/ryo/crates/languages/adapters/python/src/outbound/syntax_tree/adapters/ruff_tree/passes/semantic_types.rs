//! Shared typed indices, raw records, and formatting helpers for Python semantic traversal.

use super::super::constants::BUILTIN_MODULE;
use super::super::types::{
    AnnotationOrigin, DeclKind, IdentSlice, QualifiedText, ScopeDepth, ScopeIdx, ScopedSpan,
    SpanKey,
};
use super::binding_target::BindingInit;
use compact_str::CompactString;
use ruff_python_ast::name::QualifiedName;
use ruff_python_ast::{Expr, NodeKind as RuffNodeKind, Stmt};
use ruff_python_semantic::{
    BindingId, BindingKind, ScopeId, ScopeKind, SemanticModel, SemanticModelFlags, Snapshot,
};
use ruff_text_size::TextRange;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Exact occurrence span and native Ruff AST discriminant passed into `SemanticDriver::bind_in_scope`.
#[derive(Clone, Copy)]
pub(super) struct OccSite {
    /// Source byte range of the binding AST node.
    pub(super) range: TextRange,
    /// Native Ruff AST node discriminant disambiguating equal-span wrappers.
    pub(super) kind: RuffNodeKind,
}

/// Exact AST target identity pairing collision-free `ScopedSpan` with native Ruff `NodeKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct SemanticTarget {
    /// Owning tree origin and raw byte span.
    pub(in super::super) span: ScopedSpan,
    /// Native Ruff AST node discriminant disambiguating equal-span wrappers (e.g. `ModModule` vs `StmtFunctionDef`).
    pub(in super::super) kind: RuffNodeKind,
}

/// Closed optional semantic target anchor for O(1) `declaration`/`shadowed` lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum SemanticAnchor {
    /// No target AST node exists for this semantic link.
    Absent,
    /// Resolved target AST node identity within its owning parsed tree.
    Found(SemanticTarget),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RawCount(pub(super) usize);

/// Nesting depth inside branching control-flow statements (`if`/`for`/`while`/`try`/`match`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BranchDepth(pub(super) usize);

/// Raw resolution recorded during AST traversal before symbol-chain finalization.
#[derive(Clone, Copy)]
pub(super) enum OccResolution {
    /// Resolved to a concrete `BindingId` in `SemanticModel::bindings`.
    Binding(BindingId),
    /// Resolved to a global `Deletion` binding that unshadows a Python builtin.
    DeletedGlobalBuiltin(BindingId),
    /// Unbound read after deleting a global binding that unshadowed a Python builtin.
    UnboundDeletedBuiltin,
    /// Resolved to a Python builtin.
    Builtin,
    /// Resolved to an explicit `global` name without a static module binding.
    ExternalGlobal,
    /// Unbound name.
    Unbound,
}

/// Compact per-occurrence qualified-name prefix tag (zero per-node heap alloc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QualPrefix {
    /// Not an import or builtin reference.
    None,
    /// Python builtin (`builtins.<head>[.<attrs>...]`).
    Builtin,
    /// Interned import prefix stored at `PySemantic::import_prefixes[idx]`.
    Import(u32),
}

/// Closed lookup result for lazy qualified-name resolution.
pub(super) enum QualMatch {
    /// Expression has no imported or builtin qualified name.
    Absent,
    /// Resolved dotted qualified name.
    Found(QualifiedText),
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
    /// Raised when import-derived qualification remains valid at this occurrence (not overwritten).
    pub(super) qual_eligible: Flag,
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
    /// Recorded binding occurrences in walk order (`(SemanticTarget, RecordedOcc)`).
    pub(super) occurrences: Vec<(SemanticTarget, RecordedOcc)>,
    /// Owning lexical scope ordinal keyed by `ScopedSpan`.
    pub(super) node_scopes: FxHashMap<ScopedSpan, ScopeIdx>,
    /// Per-`BindingId` read count subtractions for pre-hoist outer reads reassigned to locals.
    pub(super) suppressed_reads: Vec<RawCount>,
    /// Per-`BindingId` extra read counts (e.g. decoded stringized annotations).
    pub(super) extra_reads: Vec<RawCount>,
    /// Per-`BindingId` extra write counts (`AugAssign`).
    pub(super) extra_writes: Vec<RawCount>,
    /// Proxy binding index -> target outer `BindingId` for `global`/`nonlocal` writes.
    pub(super) directive_targets: FxHashMap<BindingIdx, BindingId>,
    /// Dense `BindingId::index()` -> canonical AST node anchor for O(1) `declaration`/`shadowed` lookup.
    pub(super) binding_nodes: Vec<SemanticAnchor>,
    /// Binding index -> captured RHS initializer for `SyntaxProperty::BindingTarget`.
    pub(super) binding_inits: FxHashMap<BindingIdx, BindingInit>,
    /// Sibling-branch reaching-definition links.
    pub(super) branch_aliases: Vec<BranchAlias>,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: [u64; 4],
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
    /// Index into `SemanticDriver::occurrences` for this read `ExprName`.
    pub(super) occ_idx: usize,
    /// Byte start offset of this read `ExprName`.
    pub(super) occ_start: u32,
    /// Identifier text.
    pub(super) name: IdentSlice<'ast>,
    /// Previous outer `BindingId` whose read count must be subtracted if hoisted locally.
    pub(super) prev_outer: OptBinding,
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

/// Construct a collision-free `SemanticTarget` key from an AST origin, `TextRange`, and native `NodeKind`.
#[inline]
pub(super) fn target(
    origin: AnnotationOrigin,
    range: TextRange,
    kind: RuffNodeKind,
) -> SemanticTarget {
    SemanticTarget {
        span: scoped_span(origin, range),
        kind,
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
        let mut out = CompactString::with_capacity(len);
        out.push_str(BUILTIN_MODULE);
        for part in rest {
            out.push('.');
            out.push_str(part);
        }
        return QualifiedText(out);
    }
    let len = segments.iter().map(|part| part.len() + 1).sum::<usize>();
    let mut out = CompactString::with_capacity(len);
    for (idx, part) in segments.iter().enumerate() {
        if idx > 0 {
            out.push('.');
        }
        out.push_str(part);
    }
    QualifiedText(out)
}

/// Map a `ruff_python_semantic::Binding` + owning `ScopeKind` onto Ryo's canonical `DeclKind`.
pub(super) fn map_decl_kind(
    binding: &ruff_python_semantic::Binding<'_>,
    scope_kind: ScopeKind<'_>,
) -> DeclKind {
    if binding.is_deferred_type_alias() {
        return DeclKind::TypeAlias;
    }
    match &binding.kind {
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

/// Paired all-reference and value-load site read counts computed in one single pass.
pub(super) struct PairedSiteReads {
    /// Total resolved references (loads + deletions) per `BindingId::index()`.
    pub(super) all_reads: Vec<RawCount>,
    /// Runtime `ExprContext::Load` value reads per `BindingId::index()`.
    pub(super) value_reads: Vec<RawCount>,
}

/// Compute both all-reference and value-load site read counts in a single pass.
pub(super) fn compute_paired_site_reads(
    semantic: &SemanticModel<'_>,
    suppressed_reads: &[RawCount],
    extra_reads: &[RawCount],
    branch_aliases: &[BranchAlias],
) -> PairedSiteReads {
    let n = semantic.bindings.len();
    let mut all_reads = Vec::with_capacity(n);
    let mut value_reads = Vec::with_capacity(n);
    for (idx, binding) in semantic.bindings.iter().enumerate() {
        let total = binding.references.len();
        let loads = if total == 0 {
            0
        } else {
            binding
                .references
                .iter()
                .filter(|&&ref_id| semantic.reference(ref_id).is_load())
                .count()
        };
        let suppressed = suppressed_reads.get(idx).map_or(0, |count| count.0);
        let extra = extra_reads.get(idx).map_or(0, |count| count.0);
        all_reads.push(RawCount(total.saturating_sub(suppressed) + extra));
        value_reads.push(RawCount(loads.saturating_sub(suppressed) + extra));
    }
    for BranchAlias { older, newer } in branch_aliases.iter().rev() {
        let add_all = all_reads.get(newer.index()).map_or(0, |count| count.0);
        if let Some(older_slot) = all_reads.get_mut(older.index()) {
            older_slot.0 = older_slot.0.saturating_add(add_all);
        }
        let add_val = value_reads.get(newer.index()).map_or(0, |count| count.0);
        if let Some(older_slot) = value_reads.get_mut(older.index()) {
            older_slot.0 = older_slot.0.saturating_add(add_val);
        }
    }
    PairedSiteReads {
        all_reads,
        value_reads,
    }
}

/// Compute lexical nesting depth for every scope in `semantic.scopes`.
pub(super) fn compute_scope_depths(semantic: &SemanticModel<'_>) -> Vec<ScopeDepth> {
    let scope_count = semantic.scopes.len();
    let mut scope_depths = vec![ScopeDepth(0); scope_count];
    for (idx, slot) in scope_depths.iter_mut().enumerate().skip(1) {
        let Ok(raw_id) = u32::try_from(idx) else {
            break;
        };
        let sid = ScopeId::from_u32(raw_id);
        let depth = semantic.scopes.ancestor_ids(sid).count().saturating_sub(1);
        *slot = ScopeDepth(i64::try_from(depth).unwrap_or(0));
    }
    scope_depths
}

/// Return the first non-proxy lexical binding in `anc`'s chain starting at `head_bid`.
fn first_lexical_binding(
    semantic: &SemanticModel<'_>,
    anc: &ruff_python_semantic::Scope<'_>,
    head_bid: BindingId,
) -> OptBinding {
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
    OptBinding::None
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
        if let Some(head_bid) = anc.get(name.0)
            && let OptBinding::Some(found) = first_lexical_binding(semantic, anc, head_bid)
        {
            return OptBinding::Some(found);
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
