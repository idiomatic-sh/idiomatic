//! Shared compact indices, scope regions, scratch buffers, and value types for Python semantics.

use super::super::constants::{
    SEMANTIC_AUX_SOFT_CAP, SEMANTIC_BINDINGS_SOFT_CAP, SEMANTIC_OCC_SOFT_CAP,
    SEMANTIC_SCOPES_SOFT_CAP,
};
use super::super::types::{
    AccessCount, AnnotationOrigin, DeclKind, PackedOrigin, ScopeIdx, ScopedSpan, SpanKey, SymbolIdx,
};
use compact_str::CompactString;
use ruff_python_ast::NodeKind as RuffNodeKind;
use ruff_python_semantic::{BindingFlags, BindingId, ScopeId, SemanticModelFlags};
use ruff_text_size::TextRange;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Typed index into `SemanticArena::scope_heads`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct HeadIdx(pub(super) u32);

/// Monotonic branch arm ordinal for O(1) sibling-branch alias detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct BranchId(pub(super) u32);

/// Start index into `SemanticArena::scope_globals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct GlobalDeclIdx(pub(super) u32);

/// Count of entries in `SemanticArena::scope_globals` for one scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct GlobalDeclCount(pub(super) u32);

/// Start offset into `PySemantic::additional_decls`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct DeclOffset(pub(in super::super) u32);

/// Count of subsequent declarations in `PySemantic::additional_decls` for one symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(in super::super) struct DeclCount(pub(in super::super) u32);

/// Index into `PySemantic::scope_regions` (with [`NO_REGION_PARENT`] as top-level sentinel).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct RegionIdx(pub(super) u32);

/// Sentinel indicating a top-level [`ScopeRegion`] with no enclosing region.
pub(super) const NO_REGION_PARENT: RegionIdx = RegionIdx(u32::MAX);

/// Insertion sequence tiebreaker for identical-span [`ScopeRegion`] records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(super) struct RegionSeq(pub(super) u32);

/// Index into `SemanticScratch::occurrences` for deferred local-hoist fixups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(super) struct OccIdx(pub(super) usize);

/// Index into `PySemantic::import_prefixes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub(in super::super) struct ImportPrefixIdx(pub(super) u32);

/// Typed index into `PySemantic::module_prefixes` sharing one module path across imported members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct ModulePrefixId(pub(super) u32);

/// Shared deduplicated module-prefix string stored once in `PySemantic::module_prefixes`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct ModulePrefixText(pub(in super::super) Box<str>);

/// Compact imported member identifier stored in [`ImportPrefixEntry::FromMember`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct MemberName(pub(in super::super) CompactString);

/// Borrowed dotted tail slice passed to qualified-name rendering helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct TailText<'a>(pub(in super::super) &'a str);

/// 256-bit bloom filter of identifier names that resolved to an import or builtin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct QualHeadBloom(pub(super) [u64; 4]);

impl QualHeadBloom {
    /// Empty bloom filter with all bits cleared.
    pub(super) const EMPTY: Self = Self([0_u64; 4]);
}

/// Compact 4-byte arena index corresponding to `ruff_python_semantic::BindingId::index()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub(in super::super) struct BindingIdx(pub(in super::super) u32);

/// Sentinel [`FinalOcc::bid`] indicating no concrete `BindingId` is attached.
pub(in super::super) const NO_BINDING_IDX: BindingIdx = BindingIdx(u32::MAX);

impl From<BindingId> for BindingIdx {
    #[inline]
    fn from(id: BindingId) -> Self {
        match u32::try_from(id.index()) {
            Ok(raw) => Self(raw),
            Err(_) => NO_BINDING_IDX,
        }
    }
}

/// Composite key pairing a lexical `ScopeId` with a `BindingId` for import invalidation tracking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ScopeBindingKey {
    /// Scope where the overwriting `global`/`nonlocal` write occurred.
    pub(super) scope: ScopeId,
    /// Target binding whose import qualification was invalidated in `scope`.
    pub(super) binding: BindingId,
}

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

/// Internal invariant error raised when an arena lookup receives an invalid or overflowed handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArenaHandleError {
    /// `BindingId` did not index a live entry in `SemanticArena::bindings`.
    InvalidBinding(BindingId),
    /// `ScopeId` did not index a live entry in `SemanticArena::scopes`.
    InvalidScope(ScopeId),
    /// Intrusive scope-head index did not index a live entry in `SemanticArena::scope_heads`.
    InvalidHead(HeadIdx),
    /// Finalized occurrence referenced a `BindingId` that received no concrete `BindingTarget`.
    UnresolvedBinding(BindingId),
    /// An internal 32-bit arena table index exceeded `u32::MAX`.
    CapacityOverflow,
}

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
pub(in super::super) enum ImportPrefixEntry {
    /// Whole module prefix (`import pkg.sub as ps` or `import pkg`): shares `module_prefixes[id]`.
    Module(ModulePrefixId),
    /// Member imported from a shared module (`from long_mod import member`): stores `long_mod` once.
    FromMember {
        /// Shared index into `PySemantic::module_prefixes`.
        module: ModulePrefixId,
        /// Imported member identifier without duplicating the module prefix.
        member: MemberName,
    },
}

/// Nesting depth inside branching control-flow statements (`if`/`for`/`while`/`try`/`match`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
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
    Some(BranchId),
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

/// Compact per-scope metadata stored flat in `SemanticArena::scopes`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaScope {
    /// Lexical scope kind.
    pub(super) kind: ArenaScopeKind,
    /// Enclosing parent scope.
    pub(super) parent: OptScopeId,
    /// Raised if this scope contains `from ... import *`.
    pub(super) uses_star_imports: Flag,
    /// Start index into `SemanticArena::scope_globals`.
    pub(super) globals_start: GlobalDeclIdx,
    /// Count of entries in `SemanticArena::scope_globals`.
    pub(super) globals_len: GlobalDeclCount,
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
#[repr(transparent)]
pub(in super::super) struct QualPrefix(u32);

impl QualPrefix {
    /// Not an import or builtin reference.
    pub(in super::super) const NONE: Self = Self(u32::MAX);
    /// Python builtin (`builtins.<head>[.<attrs>...]`).
    pub(in super::super) const BUILTIN: Self = Self(u32::MAX - 1);

    /// Construct an interned import prefix tag pointing into `PySemantic::import_prefixes`.
    #[inline]
    pub(super) const fn import(idx: ImportPrefixIdx) -> Self {
        Self(idx.0)
    }

    /// Decode into an unpacked `QualPrefixKind` for exhaustive matching.
    #[inline]
    pub(in super::super) const fn decode(self) -> QualPrefixKind {
        if self.0 == u32::MAX {
            QualPrefixKind::None
        } else if self.0 == u32::MAX - 1 {
            QualPrefixKind::Builtin
        } else {
            QualPrefixKind::Import(ImportPrefixIdx(self.0))
        }
    }
}

/// Unpacked classification of a [`QualPrefix`] tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum QualPrefixKind {
    /// Not an import or builtin reference.
    None,
    /// Python builtin reference.
    Builtin,
    /// Interned import prefix index.
    Import(ImportPrefixIdx),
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

/// Walk-order recorded occurrence pairing its AST [`SemanticTarget`] with its [`RecordedOcc`].
#[derive(Clone, Copy, Debug)]
pub(super) struct RecordedEntry {
    /// AST node target identity.
    pub(super) target: SemanticTarget,
    /// Raw occurrence resolution and access mode.
    pub(super) occ: RecordedOcc,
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
    pub(super) start: Offset,
    /// Exclusive end byte offset within `origin`.
    pub(super) end: Offset,
    /// Lexical `ScopeId` owning nodes strictly inside `start..end`.
    pub(super) scope_id: ScopeIdx,
    /// Precomputed enclosing region index in `PySemantic::scope_regions` (`NO_REGION_PARENT` if top-level).
    pub(super) parent: RegionIdx,
    /// Insertion sequence tiebreaker for identical spans.
    pub(super) seq: RegionSeq,
}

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
    pub(super) all_reads: AccessCount,
    /// Resolved runtime value loads (`ExprContext::Load`) targeting this binding site.
    pub(super) value_reads: AccessCount,
    /// Extra write occurrences (`AugAssign`) targeting this binding site.
    pub(super) extra_writes: AccessCount,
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

/// Compact per-symbol summary aggregated from a lexical scope binding chain (zero heap sub-allocs).
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct SymbolSummary {
    /// Earliest declaration span in the owning lexical scope (`start` is `BindingId`).
    pub(in super::super) primary: ByteSpan,
    /// Exact AST anchor of the primary declaration production, if recorded.
    pub(in super::super) primary_node: SemanticAnchor,
    /// Nearest enclosing-scope binding's AST node span shadowed by this symbol, if any.
    pub(in super::super) shadowed_node: SemanticAnchor,
    /// Start offset into `PySemantic::additional_decls`.
    pub(in super::super) additional_start: DeclOffset,
    /// Count of subsequent declaration spans in `PySemantic::additional_decls`.
    pub(in super::super) additional_len: DeclCount,
    /// Owning lexical scope ordinal.
    pub(in super::super) scope_id: ScopeIdx,
    /// Total resolved reads across every binding site of this symbol.
    pub(in super::super) reads: AccessCount,
    /// Total resolved runtime value loads (excluding `del` targets) across this symbol.
    pub(in super::super) value_reads: AccessCount,
    /// Total write/rebind occurrences after the primary declaration.
    pub(in super::super) writes: AccessCount,
    /// Primary declaration `BindingIdx` for lazy `BindingTarget` resolution.
    pub(in super::super) primary_bid: BindingIdx,
    /// Canonical declaration kind from the primary binding.
    pub(in super::super) kind: DeclKind,
    /// Raised when this symbol is never deleted in its owning scope.
    pub(in super::super) undeleted: Flag,
}

/// Mapping from a `BindingId` to its finalized `SymbolSummary`.
#[derive(Clone, Copy, Debug)]
pub(super) enum BindingTarget {
    /// Slot not yet assigned during finalization (invariant error if observed on a live occurrence).
    Unresolved,
    /// Resolved to lexical symbol `SymbolIdx`.
    Symbol(SymbolIdx),
    /// Explicit `global name` with no static module declaration.
    ExternalGlobal,
    /// Language-provided implicit closure cell (e.g. `__class__`) with no user declaration node.
    ImplicitBuiltin,
    /// Explicit `del name` or `except` cleanup leaving the name unbound with no lexical symbol slot.
    DeletedUnbound,
}

/// Compact 1-byte resolution kind stored in [`FinalOcc`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum FinalResKind {
    /// Resolved to concrete lexical symbol `FinalOcc::symbol`.
    Symbol,
    /// Resolved to a Python builtin.
    Builtin,
    /// Resolved to an explicit `global` name without a static module binding.
    ExternalGlobal,
    /// Unbound name.
    Unbound,
}

/// Compact 16-byte finalized occurrence record stored per `SemanticTarget`.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct FinalOcc {
    /// Lexical symbol index when `res_kind == FinalResKind::Symbol`.
    pub(in super::super) symbol: SymbolIdx,
    /// Concrete `BindingId::index()` for site reads and `binding_nodes` lookup (`NO_BINDING_IDX` if none).
    pub(in super::super) bid: BindingIdx,
    /// Compact 4-byte import/builtin prefix tag for lazy O(1) `QualifiedName` resolution.
    pub(in super::super) qual_prefix: QualPrefix,
    /// Resolution category.
    pub(in super::super) res_kind: FinalResKind,
    /// Access mode at this occurrence.
    pub(in super::super) access: BindingAccess,
    /// Raised when `BindingReads`/`BindingValueReads` report site-specific counts.
    pub(in super::super) use_site_reads: Flag,
}

/// Worker-local reusable transient semantic-driver scratch retained across Python files.
#[derive(Debug)]
pub(crate) struct SemanticScratch {
    /// Reusable flat scope arena.
    pub(super) scopes: Vec<ArenaScope>,
    /// Reusable flat binding arena.
    pub(super) bindings: Vec<ArenaBinding>,
    /// Reusable raw occurrence log populated during traversal.
    pub(super) occurrences: Vec<RecordedEntry>,
    /// Reusable proxy binding -> target outer binding map for `global`/`nonlocal` writes.
    pub(super) directive_targets: FxHashMap<BindingIdx, BindingId>,
    /// Reusable sibling-branch reaching-definition links.
    pub(super) branch_aliases: Vec<BranchAlias>,
    /// Reusable per-binding import-qualification invalidation flags.
    pub(super) invalidated_qual: Vec<Flag>,
    /// Reusable per-`(ScopeId, BindingId)` import-qualification invalidation set.
    pub(super) invalidated_scope_qual: FxHashSet<ScopeBindingKey>,
    /// Reusable finalize `BindingId -> BindingTarget` mapping.
    pub(super) targets: Vec<BindingTarget>,
    /// Reusable finalize chain scratch (reversed shadowed chain).
    pub(super) chain: Vec<BindingId>,
    /// Reusable finalize declaration-binding scratch.
    pub(super) decl_bids: Vec<BindingId>,
    /// Reusable finalize local-deletion scratch.
    pub(super) deletion_bid: Vec<BindingId>,
    /// Reusable finalize region parent-pointer stack.
    pub(super) region_stack: Vec<RegionIdx>,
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
        origin: PackedOrigin::from(origin),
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
