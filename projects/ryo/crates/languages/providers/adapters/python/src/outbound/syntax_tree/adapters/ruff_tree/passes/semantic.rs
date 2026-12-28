//! Compact reusable Python semantic tables built lazily on demand over [`SemanticArena`].

use super::super::constants::{
    ADDITIONAL_DECL, KIND_GLOBAL, PRIMARY_DECL, SEMANTIC_AUX_SOFT_CAP, SEMANTIC_BINDINGS_SOFT_CAP,
    SEMANTIC_OCC_SOFT_CAP, SEMANTIC_SCOPES_SOFT_CAP, SEMANTIC_SYMBOLS_SOFT_CAP,
};
use super::super::types::{
    AccessCount, AnnotationOrigin, DeclKind, FactBytesLookup, PackedOrigin, ScopeDepth, ScopeIdx,
    StringAnnotations, SymbolIdx,
};
use super::binding_target::{self, BindingTargetTable};
use super::semantic_finalize;
use super::semantic_qual;
use super::semantic_types::{
    ArenaHandleError, BindingIdx, ImportPrefixEntry, NO_REGION_PARENT, QualPrefix, RecordedOcc,
    ScopeRegion, SemanticAnchor, SemanticScratch, SemanticTarget,
};
use super::semantic_visit;
use core::cell::Cell;
use ruff_python_ast::{AnyNodeRef, Mod, NodeKind as RuffNodeKind, PythonVersion};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{SemanticEdge, SemanticSummaryMask};
use ryo_language::{ByteSpan, Flag, SyntaxProperty};

/// Sentinel `FinalOcc::bid` indicating no concrete `BindingId` is attached.
pub(super) const NO_BINDING_IDX: u32 = u32::MAX;

/// Compact per-symbol summary aggregated from a lexical scope binding chain (zero heap sub-allocs).
#[derive(Clone, Copy, Debug)]
pub(super) struct SymbolSummary {
    /// Earliest declaration span in the owning lexical scope (`start` is `BindingId`).
    pub(super) primary: ByteSpan,
    /// Exact AST anchor of the primary declaration production, if recorded.
    pub(super) primary_node: SemanticAnchor,
    /// Nearest enclosing-scope binding's AST node span shadowed by this symbol, if any.
    pub(super) shadowed_node: SemanticAnchor,
    /// Start offset into `PySemantic::additional_decls`.
    pub(super) additional_start: u32,
    /// Count of subsequent declaration spans in `PySemantic::additional_decls`.
    pub(super) additional_len: u32,
    /// Owning lexical scope ordinal.
    pub(super) scope_id: ScopeIdx,
    /// Total resolved reads across every binding site of this symbol.
    pub(super) reads: AccessCount,
    /// Total resolved runtime value loads (excluding `del` targets) across this symbol.
    pub(super) value_reads: AccessCount,
    /// Total write/rebind occurrences after the primary declaration.
    pub(super) writes: AccessCount,
    /// Primary declaration `BindingIdx` for lazy `BindingTarget` resolution.
    pub(super) primary_bid: BindingIdx,
    /// Canonical declaration kind from the primary binding.
    pub(super) kind: DeclKind,
    /// Raised when this symbol is never deleted in its owning scope.
    pub(super) undeleted: Flag,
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
pub(super) enum FinalResKind {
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
pub(super) struct FinalOcc {
    /// Lexical symbol index when `res_kind == FinalResKind::Symbol`.
    pub(super) symbol: u32,
    /// Concrete `BindingId::index()` for site reads and `binding_nodes` lookup (`NO_BINDING_IDX` if none).
    pub(super) bid: u32,
    /// Compact 4-byte import/builtin prefix tag for lazy O(1) `QualifiedName` resolution.
    pub(super) qual_prefix: QualPrefix,
    /// Resolution category.
    pub(super) res_kind: FinalResKind,
    /// Access mode at this occurrence.
    pub(super) access: BindingAccess,
    /// Raised when `BindingReads`/`BindingValueReads` report site-specific counts.
    pub(super) use_site_reads: Flag,
}

/// Single-slot inline cache avoiding repeated `FxHashMap` probes on the same AST node.
#[derive(Clone, Copy, Debug)]
pub(super) enum LastOccCache {
    /// Cache slot empty.
    Empty,
    /// Last queried `SemanticTarget` was absent from `occurrences`.
    Absent(SemanticTarget),
    /// Last queried `SemanticTarget` resolved to `FinalOcc`.
    Found(SemanticTarget, FinalOcc),
}

/// Outcome of a cached `PySemantic::lookup_occ` probe.
#[derive(Clone, Copy)]
enum OccLookup {
    /// Span has no recorded binding occurrence.
    Absent,
    /// Span resolved to `FinalOcc`.
    Found(FinalOcc),
}

/// Outcome of resolving a node's lexical `ScopeId` via [`PySemantic::lookup_scope`].
#[derive(Clone, Copy)]
enum ScopeLookup {
    /// Node does not fall inside a recorded scope region.
    Absent,
    /// Owning lexical scope ordinal.
    Found(u32),
}

/// Closed outcome of classifying a [`SemanticTarget`] into its per-occurrence summary mask.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum OccSummary {
    /// Target has no recorded binding occurrence.
    Absent,
    /// Target is a binding occurrence with these raised semantic summary bits.
    Present(SemanticSummaryMask),
}

/// Lazily built, worker-reusable per-file Python semantic tables.
#[derive(Debug)]
pub(in super::super) struct PySemantic {
    /// Lexical nesting depth indexed by `ScopeId::index()`.
    pub(super) scope_depths: Vec<ScopeDepth>,
    /// Preorder-sorted scope regions with parent pointers for O(log S) `ScopeId` lookup.
    pub(super) scope_regions: Vec<ScopeRegion>,
    /// Compact per-symbol summaries.
    pub(super) symbols: Vec<SymbolSummary>,
    /// Flattened additional declaration spans referenced by `SymbolSummary`.
    pub(super) additional_decls: Vec<ByteSpan>,
    /// Per-`BindingId` finalized site read counts (loads + deletes).
    pub(super) site_reads: Vec<AccessCount>,
    /// Per-`BindingId` finalized site value-read counts (loads only).
    pub(super) site_value_reads: Vec<AccessCount>,
    /// Dense `BindingId::index()` -> canonical AST node anchor for O(1) `declaration` lookup.
    pub(super) binding_nodes: Vec<SemanticAnchor>,
    /// Finalized binding occurrences keyed by compact 16-byte `SemanticTarget`.
    pub(super) occurrences: FxHashMap<SemanticTarget, FinalOcc>,
    /// Deduplicated module-prefix strings shared by `import_prefixes` (`O(L)` storage).
    pub(super) module_prefixes: Vec<Box<str>>,
    /// Compact `O(K + L)` interned import prefixes referenced by `FinalOcc::qual_prefix`.
    pub(super) import_prefixes: Vec<ImportPrefixEntry>,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: [u64; 4],
    /// Inline 1-entry lookup cache for consecutive semantic property queries on the same node.
    pub(super) last_occ: Cell<LastOccCache>,
    /// Sound file-level semantic summary bitmask computed once when semantic tables are built.
    pub(in super::super) summary: SemanticSummaryMask,
}

impl PySemantic {
    /// Allocate an empty reusable `PySemantic` shell (zero eager heap allocations).
    pub(in super::super) fn new_empty() -> Self {
        Self {
            scope_depths: Vec::new(),
            scope_regions: Vec::new(),
            symbols: Vec::new(),
            additional_decls: Vec::new(),
            site_reads: Vec::new(),
            site_value_reads: Vec::new(),
            binding_nodes: Vec::new(),
            occurrences: FxHashMap::with_hasher(FxBuildHasher),
            module_prefixes: Vec::new(),
            import_prefixes: Vec::new(),
            qual_head_bloom: [0; 4],
            last_occ: Cell::new(LastOccCache::Empty),
            summary: SemanticSummaryMask::EMPTY,
        }
    }

    /// Clear all per-file tables and shrink oversized capacities back to bounded soft caps.
    pub(in super::super) fn reset_bounded(&mut self) {
        self.scope_depths.clear();
        if self.scope_depths.capacity() > SEMANTIC_SCOPES_SOFT_CAP {
            self.scope_depths.shrink_to(SEMANTIC_SCOPES_SOFT_CAP);
        }
        self.scope_regions.clear();
        if self.scope_regions.capacity() > SEMANTIC_SCOPES_SOFT_CAP {
            self.scope_regions.shrink_to(SEMANTIC_SCOPES_SOFT_CAP);
        }
        self.symbols.clear();
        if self.symbols.capacity() > SEMANTIC_SYMBOLS_SOFT_CAP {
            self.symbols.shrink_to(SEMANTIC_SYMBOLS_SOFT_CAP);
        }
        self.additional_decls.clear();
        if self.additional_decls.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.additional_decls.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.site_reads.clear();
        if self.site_reads.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.site_reads.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.site_value_reads.clear();
        if self.site_value_reads.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.site_value_reads.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.binding_nodes.clear();
        if self.binding_nodes.capacity() > SEMANTIC_BINDINGS_SOFT_CAP {
            self.binding_nodes.shrink_to(SEMANTIC_BINDINGS_SOFT_CAP);
        }
        self.occurrences.clear();
        if self.occurrences.capacity() > SEMANTIC_OCC_SOFT_CAP {
            self.occurrences.shrink_to(SEMANTIC_OCC_SOFT_CAP);
        }
        self.module_prefixes.clear();
        if self.module_prefixes.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.module_prefixes.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.import_prefixes.clear();
        if self.import_prefixes.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.import_prefixes.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.qual_head_bloom = [0; 4];
        self.last_occ.set(LastOccCache::Empty);
        self.summary = SemanticSummaryMask::EMPTY;
    }

    /// Measure retained heap capacity bytes across all reusable semantic tables (telemetry tests).
    #[cfg(test)]
    pub(in super::super) fn retained_capacity_bytes(&self) -> usize {
        self.scope_depths
            .capacity()
            .saturating_mul(size_of::<ScopeDepth>())
            .saturating_add(
                self.scope_regions
                    .capacity()
                    .saturating_mul(size_of::<ScopeRegion>()),
            )
            .saturating_add(
                self.symbols
                    .capacity()
                    .saturating_mul(size_of::<SymbolSummary>()),
            )
            .saturating_add(
                self.additional_decls
                    .capacity()
                    .saturating_mul(size_of::<ByteSpan>()),
            )
            .saturating_add(
                self.site_reads
                    .capacity()
                    .saturating_mul(size_of::<AccessCount>()),
            )
            .saturating_add(
                self.site_value_reads
                    .capacity()
                    .saturating_mul(size_of::<AccessCount>()),
            )
            .saturating_add(
                self.binding_nodes
                    .capacity()
                    .saturating_mul(size_of::<SemanticAnchor>()),
            )
            .saturating_add(
                self.occurrences
                    .capacity()
                    .saturating_mul(size_of::<(SemanticTarget, FinalOcc)>()),
            )
            .saturating_add(
                self.module_prefixes
                    .capacity()
                    .saturating_mul(size_of::<Box<str>>()),
            )
            .saturating_add(
                self.import_prefixes
                    .capacity()
                    .saturating_mul(size_of::<ImportPrefixEntry>()),
            )
    }

    /// Upper bound on retained semantic table bytes derived from soft caps (telemetry tests).
    #[cfg(test)]
    pub(in super::super) const fn soft_cap_bytes() -> usize {
        let map_cap = SEMANTIC_OCC_SOFT_CAP.saturating_mul(2_usize);
        SEMANTIC_SCOPES_SOFT_CAP
            .saturating_mul(size_of::<ScopeDepth>())
            .saturating_add(SEMANTIC_SCOPES_SOFT_CAP.saturating_mul(size_of::<ScopeRegion>()))
            .saturating_add(SEMANTIC_SYMBOLS_SOFT_CAP.saturating_mul(size_of::<SymbolSummary>()))
            .saturating_add(SEMANTIC_AUX_SOFT_CAP.saturating_mul(size_of::<ByteSpan>()))
            .saturating_add(SEMANTIC_BINDINGS_SOFT_CAP.saturating_mul(size_of::<AccessCount>()))
            .saturating_add(SEMANTIC_BINDINGS_SOFT_CAP.saturating_mul(size_of::<AccessCount>()))
            .saturating_add(SEMANTIC_BINDINGS_SOFT_CAP.saturating_mul(size_of::<SemanticAnchor>()))
            .saturating_add(map_cap.saturating_mul(size_of::<(SemanticTarget, FinalOcc)>()))
            .saturating_add(SEMANTIC_AUX_SOFT_CAP.saturating_mul(size_of::<Box<str>>()))
            .saturating_add(SEMANTIC_AUX_SOFT_CAP.saturating_mul(size_of::<ImportPrefixEntry>()))
    }

    /// Populate `self` in place with unified semantic, binding, scope, and qualified-name tables.
    pub(in super::super) fn build_into(
        &mut self,
        module: &Mod,
        source_type: ruff_python_ast::PySourceType,
        target_version: PythonVersion,
        annotations: &StringAnnotations,
        scratch: &mut SemanticScratch,
    ) -> Result<(), WalkError> {
        match semantic_visit::run_into(
            module,
            source_type,
            target_version,
            annotations,
            semantic_visit::RunBuffers { scratch, out: self },
        ) {
            Ok(()) => {
                self.compute_summary(&scratch.occurrences);
                Ok(())
            }
            Err(err) => {
                debug_assert!(
                    matches!(
                        err,
                        ArenaHandleError::InvalidBinding(_)
                            | ArenaHandleError::InvalidScope(_)
                            | ArenaHandleError::InvalidHead(_)
                            | ArenaHandleError::UnresolvedBinding(_)
                    ),
                    "unexpected semantic arena error: {err:?}"
                );
                Err(WalkError::Library)
            }
        }
    }

    /// Report whether zero binding occurrences were recorded for this file.
    #[inline]
    pub(in super::super) fn has_occurrences(&self) -> Flag {
        if self.occurrences.is_empty() {
            Flag::Lowered
        } else {
            Flag::Raised
        }
    }

    /// Collect sorted deduplicated byte spans of binding occurrences matching `required_bit`
    /// (`SemanticSummaryMask::EMPTY` collects every recorded occurrence).
    pub(in super::super) fn collect_filtered_occurrence_spans(
        &self,
        required_bit: SemanticSummaryMask,
    ) -> Vec<ByteSpan> {
        let mut spans: Vec<ByteSpan> = self
            .occurrences
            .iter()
            .filter(|&(_, &occ)| {
                required_bit == SemanticSummaryMask::EMPTY
                    || semantic_finalize::classify_occ(
                        &self.symbols,
                        &self.site_reads,
                        &self.site_value_reads,
                        occ,
                    )
                    .contains(required_bit)
                        == Flag::Raised
            })
            .map(|(target, _)| ByteSpan {
                start: target.span.span.start,
                end: target.span.span.end,
            })
            .collect();
        spans.sort_unstable_by_key(|span| (span.start, span.end));
        spans.dedup();
        spans
    }

    /// Classify `target` into its [`OccSummary`] without exposing internal occurrence records.
    #[inline]
    pub(in super::super) fn classify_target(&self, target: SemanticTarget) -> OccSummary {
        match self.occurrences.get(&target) {
            Some(&occ) => OccSummary::Present(semantic_finalize::classify_occ(
                &self.symbols,
                &self.site_reads,
                &self.site_value_reads,
                occ,
            )),
            None => OccSummary::Absent,
        }
    }

    /// Populate `self.summary` across all recorded occurrences once semantic tables are built.
    fn compute_summary(&mut self, recorded: &[(SemanticTarget, RecordedOcc)]) {
        let mut summary = SemanticSummaryMask::EMPTY;
        for &(key, _) in recorded {
            if let Some(&occ) = self.occurrences.get(&key) {
                summary = summary.union(semantic_finalize::classify_occ(
                    &self.symbols,
                    &self.site_reads,
                    &self.site_value_reads,
                    occ,
                ));
            }
        }
        self.summary = summary;
    }

    /// Lookup `FinalOcc` for `key` with 1-slot inline caching for repeated queries on one node.
    #[inline]
    fn lookup_occ(&self, key: SemanticTarget) -> OccLookup {
        match self.last_occ.get() {
            LastOccCache::Found(cached_key, occ) if cached_key == key => {
                return OccLookup::Found(occ);
            }
            LastOccCache::Absent(cached_key) if cached_key == key => return OccLookup::Absent,
            LastOccCache::Empty | LastOccCache::Absent(_) | LastOccCache::Found(_, _) => {}
        }
        if let Some(&occ) = self.occurrences.get(&key) {
            self.last_occ.set(LastOccCache::Found(key, occ));
            OccLookup::Found(occ)
        } else {
            self.last_occ.set(LastOccCache::Absent(key));
            OccLookup::Absent
        }
    }

    /// Resolve the owning lexical `ScopeId` for `key` in O(log S + depth) from `scope_regions`.
    fn lookup_scope(&self, key: SemanticTarget) -> ScopeLookup {
        if matches!(
            key.kind,
            RuffNodeKind::ModModule | RuffNodeKind::ModExpression
        ) {
            return ScopeLookup::Absent;
        }
        let origin = key.span.origin;
        let start = u32::from(key.span.span.start);
        let end = u32::from(key.span.span.end);
        let target_key = (origin.sort_key(), start);
        let pos = self
            .scope_regions
            .partition_point(|reg| (reg.origin.sort_key(), reg.start) <= target_key);
        if let Some(last_idx) = pos.checked_sub(1) {
            let mut cur = u32::try_from(last_idx).unwrap_or(NO_REGION_PARENT);
            while cur != NO_REGION_PARENT {
                let Some(&reg) = self
                    .scope_regions
                    .get(usize::try_from(cur).unwrap_or(usize::MAX))
                else {
                    break;
                };
                if reg.origin != origin {
                    break;
                }
                if reg.start <= start && end <= reg.end {
                    return ScopeLookup::Found(reg.scope_id);
                }
                cur = reg.parent;
            }
        }
        if origin == PackedOrigin::MAIN {
            ScopeLookup::Found(0)
        } else {
            ScopeLookup::Absent
        }
    }

    /// Inspect `SyntaxProperty::QualifiedName` bytes without heap allocation.
    #[inline]
    pub(in super::super) fn with_qualified_name_bytes<R>(
        &self,
        ast: AnyNodeRef<'_>,
        origin: AnnotationOrigin,
        inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesLookup<R> {
        semantic_qual::with_ast_qualified_bytes(
            ast,
            origin,
            &self.module_prefixes,
            &self.import_prefixes,
            &self.qual_head_bloom,
            |head_key| match self.lookup_occ(head_key) {
                OccLookup::Found(occ) => occ.qual_prefix,
                OccLookup::Absent => QualPrefix::NONE,
            },
            inspect,
        )
    }

    /// Inspect `SyntaxProperty::BindingKind` bytes without heap allocation.
    #[inline]
    pub(in super::super) fn with_binding_kind_bytes<R>(
        &self,
        key: SemanticTarget,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesLookup<R> {
        let OccLookup::Found(occ) = self.lookup_occ(key) else {
            return FactBytesLookup::Absent;
        };
        match occ.res_kind {
            FinalResKind::Symbol => {
                match self
                    .symbols
                    .get(usize::try_from(occ.symbol).unwrap_or(usize::MAX))
                {
                    Some(sym) => {
                        FactBytesLookup::Found(inspect(<&'static str>::from(sym.kind).as_bytes()))
                    }
                    None => FactBytesLookup::Absent,
                }
            }
            FinalResKind::ExternalGlobal => FactBytesLookup::Found(inspect(KIND_GLOBAL.as_bytes())),
            FinalResKind::Builtin | FinalResKind::Unbound => FactBytesLookup::Absent,
        }
    }

    /// Answer `SyntaxProperty::QualifiedName` lazily for `ExprName` / `ExprAttribute`.
    pub(in super::super) fn qualified_name(
        &self,
        ast: AnyNodeRef<'_>,
        origin: AnnotationOrigin,
    ) -> SyntaxValue {
        semantic_qual::resolve_ast_qualified(
            ast,
            origin,
            &self.module_prefixes,
            &self.import_prefixes,
            |head_key| match self.lookup_occ(head_key) {
                OccLookup::Found(occ) => occ.qual_prefix,
                OccLookup::Absent => QualPrefix::NONE,
            },
        )
    }

    /// Resolve a pure O(1) semantic edge (`Declaration` or `Shadowed`) to its target `SemanticAnchor`.
    pub(in super::super) fn semantic_anchor(
        &self,
        key: SemanticTarget,
        edge: SemanticEdge,
    ) -> SemanticAnchor {
        let OccLookup::Found(occ) = self.lookup_occ(key) else {
            return SemanticAnchor::Absent;
        };
        if occ.res_kind != FinalResKind::Symbol {
            return SemanticAnchor::Absent;
        }
        let Some(sym) = self
            .symbols
            .get(usize::try_from(occ.symbol).unwrap_or(usize::MAX))
        else {
            return SemanticAnchor::Absent;
        };
        match edge {
            SemanticEdge::Declaration => {
                if occ.bid != NO_BINDING_IDX
                    && let Some(&SemanticAnchor::Found(node)) = self
                        .binding_nodes
                        .get(usize::try_from(occ.bid).unwrap_or(usize::MAX))
                {
                    return SemanticAnchor::Found(node);
                }
                sym.primary_node
            }
            SemanticEdge::Shadowed => sym.shadowed_node,
        }
    }

    /// Render `SyntaxProperty::BindingTarget` text into caller-owned `out` bytes on demand.
    pub(in super::super) fn render_binding_target_into(
        &self,
        key: SemanticTarget,
        targets: &BindingTargetTable,
        out: &mut Vec<u8>,
    ) -> Result<Flag, WalkError> {
        let OccLookup::Found(occ) = self.lookup_occ(key) else {
            return Ok(Flag::Lowered);
        };
        if occ.res_kind != FinalResKind::Symbol {
            return Ok(Flag::Lowered);
        }
        let Some(&target) = targets
            .per_symbol
            .get(usize::try_from(occ.symbol).unwrap_or(usize::MAX))
        else {
            return Err(WalkError::Library);
        };
        binding_target::render_target_into(
            target,
            &targets.texts,
            &self.module_prefixes,
            &self.import_prefixes,
            out,
        )
    }

    /// Answer `SyntaxProperty::BindingTarget` from a lazily computed [`BindingTargetTable`].
    pub(in super::super) fn query_binding_target(
        &self,
        key: SemanticTarget,
        targets: &BindingTargetTable,
    ) -> Result<SyntaxValue, WalkError> {
        let OccLookup::Found(occ) = self.lookup_occ(key) else {
            return Ok(SyntaxValue::Absent);
        };
        if occ.res_kind != FinalResKind::Symbol {
            return Ok(SyntaxValue::Absent);
        }
        let Some(&target) = targets
            .per_symbol
            .get(usize::try_from(occ.symbol).unwrap_or(usize::MAX))
        else {
            return Err(WalkError::Library);
        };
        binding_target::to_syntax_value(
            target,
            &targets.texts,
            &self.module_prefixes,
            &self.import_prefixes,
        )
    }

    /// Answer a `Binding*` or `ScopeId` property for `key`.
    pub(in super::super) fn query(
        &self,
        key: SemanticTarget,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        if property == SyntaxProperty::ScopeId {
            return match self.lookup_scope(key) {
                ScopeLookup::Found(sid) => SyntaxValue::Number(i64::from(sid).into()),
                ScopeLookup::Absent => SyntaxValue::Absent,
            };
        }
        let OccLookup::Found(occ) = self.lookup_occ(key) else {
            return SyntaxValue::Absent;
        };
        if property == SyntaxProperty::BindingAccess {
            return SyntaxValue::BindingAccess(occ.access);
        }
        match occ.res_kind {
            FinalResKind::Symbol => {}
            FinalResKind::Builtin => {
                return if property == SyntaxProperty::BindingState {
                    SyntaxValue::BindingState(BindingState::Builtin)
                } else {
                    SyntaxValue::Absent
                };
            }
            FinalResKind::ExternalGlobal => return query_external_global(property),
            FinalResKind::Unbound => {
                return if property == SyntaxProperty::BindingState {
                    SyntaxValue::BindingState(BindingState::Unbound)
                } else {
                    SyntaxValue::Absent
                };
            }
        }
        let Some(sym) = self
            .symbols
            .get(usize::try_from(occ.symbol).unwrap_or(usize::MAX))
        else {
            return SyntaxValue::Absent;
        };
        self.query_symbol_property(sym, occ, property)
    }

    /// Answer a `Binding*` property for a resolved lexical `SymbolSummary`.
    fn query_symbol_property(
        &self,
        sym: &SymbolSummary,
        occ: FinalOcc,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        if property == SyntaxProperty::BindingId {
            return SyntaxValue::Number(i64::from(u32::from(sym.primary.start)).into());
        }
        if property == SyntaxProperty::BindingKind {
            return SyntaxValue::Text(<&'static str>::from(sym.kind).into());
        }
        if property == SyntaxProperty::BindingState {
            return SyntaxValue::BindingState(if sym.additional_len == 0 {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            });
        }
        if property == SyntaxProperty::BindingReads {
            let count = if occ.use_site_reads == Flag::Raised && occ.bid != NO_BINDING_IDX {
                match self
                    .site_reads
                    .get(usize::try_from(occ.bid).unwrap_or(usize::MAX))
                {
                    Some(&site_count) => site_count,
                    None => return SyntaxValue::Absent,
                }
            } else {
                sym.reads
            };
            return SyntaxValue::Number(i64::from(count.0).into());
        }
        if property == SyntaxProperty::BindingValueReads {
            let count = if occ.use_site_reads == Flag::Raised && occ.bid != NO_BINDING_IDX {
                match self
                    .site_value_reads
                    .get(usize::try_from(occ.bid).unwrap_or(usize::MAX))
                {
                    Some(&site_count) => site_count,
                    None => return SyntaxValue::Absent,
                }
            } else {
                sym.value_reads
            };
            return SyntaxValue::Number(i64::from(count.0).into());
        }
        if property == SyntaxProperty::BindingWrites {
            return SyntaxValue::Number(i64::from(sym.writes.0).into());
        }
        if property == SyntaxProperty::BindingDepth {
            return match self
                .scope_depths
                .get(usize::try_from(sym.scope_id.0).unwrap_or(usize::MAX))
            {
                Some(depth) => SyntaxValue::Number(i64::from(depth.0).into()),
                None => SyntaxValue::Absent,
            };
        }
        if property == SyntaxProperty::BindingDeclaration {
            let add_start = usize::try_from(sym.additional_start).unwrap_or(0);
            let add_len = usize::try_from(sym.additional_len).unwrap_or(0);
            let Some(extras) = self
                .additional_decls
                .get(add_start..add_start.saturating_add(add_len))
            else {
                return SyntaxValue::Absent;
            };
            let mut items = Vec::with_capacity(1 + extras.len());
            items.push(SyntaxItem {
                span: sym.primary,
                key: SyntaxItemKey::Text(PRIMARY_DECL.into()),
            });
            for &extra in extras {
                items.push(SyntaxItem {
                    span: extra,
                    key: SyntaxItemKey::Text(ADDITIONAL_DECL.into()),
                });
            }
            return SyntaxValue::Items(items.into_boxed_slice());
        }
        SyntaxValue::Absent
    }
}

/// Answer a `Binding*` property for an external `global` without a static module binding.
fn query_external_global(property: SyntaxProperty) -> SyntaxValue {
    if property == SyntaxProperty::BindingState {
        SyntaxValue::BindingState(BindingState::UniqueDeclaration)
    } else if property == SyntaxProperty::BindingKind {
        SyntaxValue::Text(KIND_GLOBAL.into())
    } else if property == SyntaxProperty::BindingDepth {
        SyntaxValue::Number(0_i64.into())
    } else {
        SyntaxValue::Absent
    }
}
