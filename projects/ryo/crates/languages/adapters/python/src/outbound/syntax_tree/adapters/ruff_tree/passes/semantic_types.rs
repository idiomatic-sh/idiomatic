//! Shared compact indices, scope regions, scratch buffers, and formatting helpers for Python semantics.

use super::super::constants::{
    SEMANTIC_AUX_SOFT_CAP, SEMANTIC_BINDINGS_SOFT_CAP, SEMANTIC_OCC_SOFT_CAP,
    SEMANTIC_SCOPES_SOFT_CAP,
};
use super::super::types::{
    AnnotationOrigin, DeclKind, IdentSlice, PackedOrigin, QualifiedText, ScopeDepth, ScopedSpan,
    SpanKey,
};
use super::semantic::BindingTarget;
use super::semantic_arena::{HeadIdx, SemanticArena};
use compact_str::CompactString;
use ruff_python_ast::{Expr, NodeKind as RuffNodeKind, Stmt};
use ruff_python_semantic::{BindingFlags, BindingId, ScopeId, SemanticModelFlags};
use ruff_text_size::TextRange;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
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

/// Compact 16-byte AST target identity pairing `ScopedSpan` with native Ruff `NodeKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) struct SemanticTarget {
    /// Owning tree origin and raw byte span (12 bytes).
    pub(in super::super) span: ScopedSpan,
    /// Native Ruff AST node discriminant disambiguating equal-span wrappers (1 byte).
    pub(in super::super) kind: RuffNodeKind,
}

/// Closed optional semantic target anchor for O(1) `declaration`/`shadowed` lookup (16 bytes via niche).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum SemanticAnchor {
    /// No target AST node exists for this semantic link.
    Absent,
    /// Resolved target AST node identity within its owning parsed tree.
    Found(SemanticTarget),
}

/// Internal invariant error raised when an arena lookup receives an invalid or unresolved handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArenaHandleError {
    /// `BindingId` did not index a live entry in `SemanticArena::bindings`.
    InvalidBinding(BindingId),
    /// `ScopeId` did not index a live entry in `SemanticArena::scopes`.
    InvalidScope(ScopeId),
    /// Intrusive scope-head index did not index a live entry in `SemanticArena::scope_heads`.
    InvalidHead(u32),
    /// Finalized occurrence referenced a `BindingId` that received no concrete `BindingTarget`.
    UnresolvedBinding(BindingId),
}

/// Typed index into `PySemantic::module_prefixes` sharing one module path across imported members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ModulePrefixId(pub(super) u32);

/// Closed optional [`ModulePrefixId`] (zero bare `Option` in production structs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum OptModulePrefix {
    /// No shared module prefix attached.
    None,
    /// Shared module prefix index into `PySemantic::module_prefixes`.
    Some(ModulePrefixId),
}

/// Compact `O(K + L)` representation of an interned import qualified-name prefix.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum ImportPrefixEntry {
    /// Whole module prefix (`import pkg.sub as ps` or `import pkg`): shares `module_prefixes[id]`.
    Module(ModulePrefixId),
    /// Member imported from a shared module (`from long_mod import member`): stores `long_mod` once.
    FromMember {
        /// Shared index into `PySemantic::module_prefixes`.
        module: ModulePrefixId,
        /// Imported member identifier without duplicating the module prefix.
        member: CompactString,
    },
}

/// Compact 4-byte arena index corresponding to `ruff_python_semantic::BindingId::index()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct BindingIdx(pub(super) u32);

impl From<BindingId> for BindingIdx {
    #[inline]
    fn from(id: BindingId) -> Self {
        Self(u32::try_from(id.index()).unwrap_or(u32::MAX))
    }
}

/// Nesting depth inside branching control-flow statements (`if`/`for`/`while`/`try`/`match`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BranchDepth(pub(super) usize);

/// Compact 4-byte optional `ScopeId` (zero bare `Option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OptScopeId {
    /// Root module has no parent scope.
    None,
    /// Enclosing parent `ScopeId`.
    Some(ScopeId),
}

/// Compact 4-byte optional `HeadIdx` (zero bare `Option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OptHeadIdx {
    /// End of scope's unique-name list.
    None,
    /// Next unique-name head index.
    Some(HeadIdx),
}

/// Compact optional branch identifier (zero bare `Option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OptBranchId {
    /// Outside any branching control-flow arm.
    None,
    /// Active unique branch arm ordinal.
    Some(u32),
}

/// Compact lexical scope kind tag stored flat in [`ArenaScope`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArenaScopeKind {
    /// Top-level module scope.
    Module,
    /// Class definition body scope.
    Class,
    /// Implicit `__class__` cell closure scope for generic methods.
    DunderClassCell,
    /// Function or async function body scope.
    Function,
    /// Comprehension or generator expression scope.
    Generator,
    /// PEP 695 type-parameter / type-alias annotation scope.
    Type,
    /// Lambda expression scope.
    Lambda,
}

/// Compact per-scope metadata stored flat in [`SemanticArena::scopes`].
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaScope {
    /// Lexical scope kind.
    pub(super) kind: ArenaScopeKind,
    /// Enclosing parent scope.
    pub(super) parent: OptScopeId,
    /// Raised if this scope contains `from ... import *`.
    pub(super) uses_star_imports: Flag,
    /// Start index into `SemanticArena::scope_globals`.
    pub(super) globals_start: u32,
    /// Count of entries in `SemanticArena::scope_globals`.
    pub(super) globals_len: u32,
    /// Head of intrusive unique-name list for this scope.
    pub(super) head_list: OptHeadIdx,
}

/// Captured scope, branch, and semantic-flag state for deferred visiting.
#[derive(Clone, Copy)]
pub(super) struct ArenaSnapshot {
    /// Active scope at capture point.
    pub(super) scope_id: ScopeId,
    /// Active branch at capture point.
    pub(super) branch_id: OptBranchId,
    /// Active semantic flags at capture point.
    pub(super) flags: SemanticModelFlags,
}

/// Compact binding classification replacing heavyweight `ruff_python_semantic::BindingKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArenaBindingKind {
    /// Bare type annotation (`x: T`).
    Annotation,
    /// Function or lambda parameter.
    Argument,
    /// Walrus target (`x := expr`).
    NamedExprAssignment,
    /// Ordinary assignment (`x = expr`).
    Assignment,
    /// PEP 695 type parameter.
    TypeParam,
    /// `for` loop or comprehension target.
    LoopVar,
    /// `with ... as target` binding.
    WithItemVar,
    /// Class definition binding.
    ClassDefinition,
    /// Function or async function definition binding.
    FunctionDefinition,
    /// `from __future__ import ...` binding.
    FutureImport,
    /// `import mod` or `import mod as alias`.
    Import,
    /// `from mod import name`.
    FromImport,
    /// `import mod.sub` binding top-level `mod`.
    SubmoduleImport,
    /// `except E as name` binding.
    BoundException,
    /// `del name` binding.
    Deletion,
    /// End-of-`except` cleanup restoring an optional shadowed binding.
    UnboundException(OptBinding),
    /// `global name` proxy pointing to an optional static module binding.
    Global(OptBinding),
    /// `nonlocal name` proxy pointing to an enclosing scope binding.
    Nonlocal(BindingId),
    /// Implicit `__class__` cell binding.
    DunderClassCell,
}

/// Raw resolution recorded during AST traversal before symbol-chain finalization.
#[derive(Clone, Copy, Debug)]
pub(super) enum OccResolution {
    /// Resolved to a concrete `BindingId` in `SemanticArena::bindings`.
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

/// Compact 4-byte per-occurrence qualified-name prefix tag (zero per-node heap alloc).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct QualPrefix(u32);

impl QualPrefix {
    /// Not an import or builtin reference.
    pub(super) const NONE: Self = Self(u32::MAX);
    /// Python builtin (`builtins.<head>[.<attrs>...]`).
    pub(super) const BUILTIN: Self = Self(u32::MAX - 1);

    /// Construct an interned import prefix tag pointing into `PySemantic::import_prefixes`.
    #[inline]
    pub(super) const fn import(idx: u32) -> Self {
        Self(idx)
    }

    /// Decode into an unpacked `QualPrefixKind` for exhaustive matching.
    #[inline]
    pub(super) const fn decode(self) -> QualPrefixKind {
        if self.0 == u32::MAX {
            QualPrefixKind::None
        } else if self.0 == u32::MAX - 1 {
            QualPrefixKind::Builtin
        } else {
            QualPrefixKind::Import(self.0)
        }
    }
}

/// Unpacked classification of a [`QualPrefix`] tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum QualPrefixKind {
    /// Not an import or builtin reference.
    None,
    /// Python builtin reference.
    Builtin,
    /// Interned import prefix index.
    Import(u32),
}

/// Closed lookup result for lazy qualified-name resolution.
pub(super) enum QualMatch {
    /// Expression has no imported or builtin qualified name.
    Absent,
    /// Resolved dotted qualified name.
    Found(QualifiedText),
}

/// Raw binding occurrence captured during traversal (16 bytes).
#[derive(Clone, Copy, Debug)]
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
#[derive(Clone, Copy, Debug)]
pub(super) struct BranchAlias {
    /// Earlier branch binding that still reaches after the join.
    pub(super) older: BindingId,
    /// Later sibling-branch binding that shadowed `older` in the scope map.
    pub(super) newer: BindingId,
}

/// Contiguous byte-span region mapped to one lexical `ScopeId` for O(log S) `ScopeId` queries.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScopeRegion {
    /// Owning tree origin (`Main` or `SubAst`).
    pub(super) origin: PackedOrigin,
    /// Inclusive start byte offset within `origin`.
    pub(super) start: u32,
    /// Exclusive end byte offset within `origin`.
    pub(super) end: u32,
    /// Lexical `ScopeId` owning nodes strictly inside `start..end`.
    pub(super) scope_id: u32,
    /// Precomputed enclosing region index in `PySemantic::scope_regions` (`u32::MAX` if top-level).
    pub(super) parent: u32,
    /// Insertion sequence tiebreaker for identical spans.
    pub(super) seq: u32,
}

/// Sentinel indicating a top-level `ScopeRegion` with no enclosing region.
pub(super) const NO_REGION_PARENT: u32 = u32::MAX;

/// Compact 48-byte `'static` binding record stored flat and reused across files.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaBinding {
    /// Source byte range of the binding site.
    pub(super) range: TextRange,
    /// Owning lexical scope.
    pub(super) scope: ScopeId,
    /// Classification of the binding site.
    pub(super) kind: ArenaBindingKind,
    /// Semantic binding flags (`GLOBAL`, `NONLOCAL`, `EXTERNAL`, `DEFERRED_TYPE_ALIAS`, etc.).
    pub(super) flags: BindingFlags,
    /// Active branch ID at binding creation for O(1) sibling-branch alias detection.
    pub(super) branch: OptBranchId,
    /// Prior binding of the same name shadowed in the same scope (intrusive chain).
    pub(super) shadowed_in_scope: OptBinding,
    /// Total resolved references (loads + deletions) targeting this binding site.
    pub(super) all_reads: u32,
    /// Resolved runtime value loads (`ExprContext::Load`) targeting this binding site.
    pub(super) value_reads: u32,
    /// Extra write occurrences (`AugAssign`) targeting this binding site.
    pub(super) extra_writes: u32,
    /// Compact interned import/builtin prefix for O(1) `QualifiedName` lookup.
    pub(super) qual_prefix: QualPrefix,
    /// Exact AST node anchor for O(1) `SemanticEdge::Declaration` / `Shadowed` navigation.
    pub(super) decl_node: SemanticAnchor,
}

impl ArenaBinding {
    /// Whether this binding was declared via `global` or shadows one.
    #[inline]
    pub(super) const fn is_global(&self) -> Flag {
        if self.flags.intersects(BindingFlags::GLOBAL) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether this binding was declared via `nonlocal` or shadows one.
    #[inline]
    pub(super) const fn is_nonlocal(&self) -> Flag {
        if self.flags.intersects(BindingFlags::NONLOCAL) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether this binding is a PEP 695 deferred type alias.
    #[inline]
    pub(super) const fn is_deferred_type_alias(&self) -> Flag {
        if self.flags.intersects(BindingFlags::DEFERRED_TYPE_ALIAS) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether this binding leaves its name unbound at runtime (`Annotation`, `Deletion`, `UnboundException`).
    #[inline]
    pub(super) const fn is_unbound(&self) -> Flag {
        if matches!(
            self.kind,
            ArenaBindingKind::Annotation
                | ArenaBindingKind::Deletion
                | ArenaBindingKind::UnboundException(_)
        ) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Worker-local reusable transient semantic-driver scratch retained across Python files.
#[derive(Debug)]
pub(crate) struct SemanticScratch {
    /// Reusable flat scope arena.
    pub(super) scopes: Vec<ArenaScope>,
    /// Reusable flat binding arena.
    pub(super) bindings: Vec<ArenaBinding>,
    /// Reusable raw occurrence log populated during traversal.
    pub(super) occurrences: Vec<(SemanticTarget, RecordedOcc)>,
    /// Reusable proxy binding -> target outer binding map for `global`/`nonlocal` writes.
    pub(super) directive_targets: FxHashMap<BindingIdx, BindingId>,
    /// Reusable sibling-branch reaching-definition links.
    pub(super) branch_aliases: Vec<BranchAlias>,
    /// Reusable per-binding import-qualification invalidation flags.
    pub(super) invalidated_qual: Vec<Flag>,
    /// Reusable per-`(ScopeId, BindingId)` import-qualification invalidation set.
    pub(super) invalidated_scope_qual: FxHashSet<(ScopeId, BindingId)>,
    /// Reusable finalize `BindingId -> BindingTarget` mapping.
    pub(super) targets: Vec<BindingTarget>,
    /// Reusable finalize chain scratch (reversed shadowed chain).
    pub(super) chain: Vec<BindingId>,
    /// Reusable finalize declaration-binding scratch.
    pub(super) decl_bids: Vec<BindingId>,
    /// Reusable finalize local-deletion scratch.
    pub(super) deletion_bid: Vec<BindingId>,
    /// Reusable finalize region parent-pointer stack.
    pub(super) region_stack: Vec<u32>,
}

impl SemanticScratch {
    /// Allocate an empty reusable semantic scratch bundle (zero eager heap allocations).
    pub(crate) fn new() -> Self {
        Self {
            scopes: Vec::new(),
            bindings: Vec::new(),
            occurrences: Vec::new(),
            directive_targets: FxHashMap::with_hasher(FxBuildHasher),
            branch_aliases: Vec::new(),
            invalidated_qual: Vec::new(),
            invalidated_scope_qual: FxHashSet::with_hasher(FxBuildHasher),
            targets: Vec::new(),
            chain: Vec::new(),
            decl_bids: Vec::new(),
            deletion_bid: Vec::new(),
            region_stack: Vec::new(),
        }
    }

    /// Clear every buffer and shrink oversized capacities back to bounded soft caps.
    pub(crate) fn reset_bounded(&mut self) {
        self.scopes.clear();
        if self.scopes.capacity() > SEMANTIC_SCOPES_SOFT_CAP {
            self.scopes.shrink_to(SEMANTIC_SCOPES_SOFT_CAP);
        }
        self.bindings.clear();
        if self.bindings.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.bindings.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.occurrences.clear();
        if self.occurrences.capacity() > SEMANTIC_OCC_SOFT_CAP {
            self.occurrences.shrink_to(SEMANTIC_OCC_SOFT_CAP);
        }
        self.directive_targets.clear();
        if self.directive_targets.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.directive_targets.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.branch_aliases.clear();
        if self.branch_aliases.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.branch_aliases.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.invalidated_qual.clear();
        if self.invalidated_qual.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.invalidated_qual.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.invalidated_scope_qual.clear();
        if self.invalidated_scope_qual.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.invalidated_scope_qual.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.targets.clear();
        if self.targets.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.targets.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.chain.clear();
        if self.chain.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.chain.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.decl_bids.clear();
        if self.decl_bids.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.decl_bids.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.deletion_bid.clear();
        if self.deletion_bid.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.deletion_bid.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.region_stack.clear();
        if self.region_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.region_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
    }
}

/// Deferred function body or lambda body queued for post-scope resolution.
pub(super) enum DeferredBody<'ast> {
    /// Deferred `def` / `async def` statement body.
    Function {
        /// Function body statements.
        body: &'ast [Stmt],
        /// Captured arena state at function scope entry.
        snapshot: ArenaSnapshot,
        /// Owning AST origin.
        origin: AnnotationOrigin,
    },
    /// Deferred `lambda` expression body.
    Lambda {
        /// Lambda body expression.
        body: &'ast Expr,
        /// Captured arena state at lambda scope entry.
        snapshot: ArenaSnapshot,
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
    /// Captured arena snapshot at the annotation/alias site.
    pub(super) snapshot: ArenaSnapshot,
    /// Owning AST origin (main file or parsed stringized annotation sub-AST).
    pub(super) origin: AnnotationOrigin,
    /// Semantic flags to activate while visiting this deferred expression.
    pub(super) extra_flags: SemanticModelFlags,
    /// Scope-lookup policy for this deferred expression.
    pub(super) scope_policy: DeferredScopePolicy,
}

/// Read recorded inside a function/lambda before local bindings finish, for `CPython` local hoisting.
pub(super) struct FunctionRead<'ast> {
    /// Index into `SemanticScratch::occurrences` for this read `ExprName`.
    pub(super) occ_idx: usize,
    /// Byte start offset of this read `ExprName`.
    pub(super) occ_start: u32,
    /// Identifier text.
    pub(super) name: IdentSlice<'ast>,
    /// Previous outer `BindingId` whose read count must be subtracted if hoisted locally.
    pub(super) prev_outer: OptBinding,
}

/// Closed optional `BindingId` (zero bare `Option` in production structs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Construct a compact 12-byte `ScopedSpan` key from an AST origin and `TextRange`.
#[inline]
pub(super) fn scoped_span(origin: AnnotationOrigin, range: TextRange) -> ScopedSpan {
    ScopedSpan {
        origin: PackedOrigin::from_origin(origin),
        span: SpanKey::from(range),
    }
}

/// Construct a collision-free 16-byte `SemanticTarget` key from an AST origin, `TextRange`, and native `NodeKind`.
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
#[inline]
pub(super) fn span_of(range: TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
    }
}

/// Map an `ArenaBinding` + owning `ArenaScopeKind` onto Ryo's canonical `DeclKind`.
pub(super) const fn map_decl_kind(binding: &ArenaBinding, scope_kind: ArenaScopeKind) -> DeclKind {
    if matches!(binding.is_deferred_type_alias(), Flag::Raised) {
        return DeclKind::TypeAlias;
    }
    match binding.kind {
        ArenaBindingKind::FunctionDefinition => DeclKind::Function,
        ArenaBindingKind::ClassDefinition => DeclKind::Class,
        ArenaBindingKind::Import
        | ArenaBindingKind::SubmoduleImport
        | ArenaBindingKind::FromImport
        | ArenaBindingKind::FutureImport => DeclKind::Import,
        ArenaBindingKind::Annotation => DeclKind::Annotation,
        ArenaBindingKind::Argument => DeclKind::Parameter,
        ArenaBindingKind::TypeParam => DeclKind::TypeParam,
        ArenaBindingKind::BoundException => DeclKind::Exception,
        ArenaBindingKind::LoopVar => {
            if matches!(scope_kind, ArenaScopeKind::Generator) {
                DeclKind::Comprehension
            } else {
                DeclKind::Loop
            }
        }
        ArenaBindingKind::Assignment
        | ArenaBindingKind::NamedExprAssignment
        | ArenaBindingKind::WithItemVar
        | ArenaBindingKind::Global(_)
        | ArenaBindingKind::Nonlocal(_)
        | ArenaBindingKind::Deletion
        | ArenaBindingKind::UnboundException(_)
        | ArenaBindingKind::DunderClassCell => DeclKind::Variable,
    }
}

/// Populate `out_depths` with lexical nesting depth for every scope in `arena.scopes`.
pub(super) fn compute_scope_depths(
    arena: &SemanticArena<'_, '_>,
    out_depths: &mut Vec<ScopeDepth>,
) -> Result<(), ArenaHandleError> {
    out_depths.clear();
    out_depths.resize(arena.scopes.len(), ScopeDepth(0));
    for (idx, scope) in arena.scopes.iter().enumerate().skip(1) {
        let parent_depth = match scope.parent {
            OptScopeId::Some(parent) => {
                out_depths
                    .get(parent.index())
                    .ok_or(ArenaHandleError::InvalidScope(parent))?
                    .0
            }
            OptScopeId::None => 0,
        };
        if let Some(slot) = out_depths.get_mut(idx) {
            *slot = ScopeDepth(parent_depth.saturating_add(1));
        }
    }
    Ok(())
}

/// Return the first non-proxy lexical binding in `scope`'s chain starting at `head_bid`.
fn first_lexical_binding(
    arena: &SemanticArena<'_, '_>,
    head_bid: BindingId,
) -> Result<OptBinding, ArenaHandleError> {
    for bid in arena.shadowed_bindings(head_bid) {
        if !matches!(
            arena.binding(bid)?.kind,
            ArenaBindingKind::Deletion
                | ArenaBindingKind::UnboundException(_)
                | ArenaBindingKind::Global(_)
                | ArenaBindingKind::Nonlocal(_)
        ) {
            return Ok(OptBinding::Some(bid));
        }
    }
    Ok(OptBinding::None)
}

/// Find the nearest enclosing-scope lexical binding shadowed by `name` in `scope_id`.
pub(super) fn find_shadowed_enclosing(
    arena: &SemanticArena<'_, '_>,
    scope_id: ScopeId,
    name: IdentSlice<'_>,
) -> Result<OptBinding, ArenaHandleError> {
    for anc_id in arena.ancestor_ids(scope_id).skip(1) {
        if arena.scope_kind(anc_id)? == ArenaScopeKind::Class {
            continue;
        }
        if let OptBinding::Some(head_bid) = arena.scope_get(anc_id, name.0)?
            && let OptBinding::Some(found) = first_lexical_binding(arena, head_bid)?
        {
            return Ok(OptBinding::Some(found));
        }
    }
    Ok(OptBinding::None)
}

/// Whether an `ArenaBindingKind` represents a concrete lexical declaration/write site.
pub(super) const fn is_decl_binding(kind: ArenaBindingKind) -> Flag {
    match kind {
        ArenaBindingKind::Deletion
        | ArenaBindingKind::UnboundException(_)
        | ArenaBindingKind::Global(_)
        | ArenaBindingKind::Nonlocal(_)
        | ArenaBindingKind::DunderClassCell => Flag::Lowered,
        ArenaBindingKind::Annotation
        | ArenaBindingKind::Argument
        | ArenaBindingKind::NamedExprAssignment
        | ArenaBindingKind::Assignment
        | ArenaBindingKind::TypeParam
        | ArenaBindingKind::LoopVar
        | ArenaBindingKind::WithItemVar
        | ArenaBindingKind::ClassDefinition
        | ArenaBindingKind::FunctionDefinition
        | ArenaBindingKind::FutureImport
        | ArenaBindingKind::Import
        | ArenaBindingKind::FromImport
        | ArenaBindingKind::SubmoduleImport
        | ArenaBindingKind::BoundException => Flag::Raised,
    }
}
