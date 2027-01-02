//! Compact reusable Python semantic tables built lazily on demand over `SemanticArena`.

use super::super::constants::{
    ADDITIONAL_DECL, KIND_GLOBAL, PRIMARY_DECL, SEMANTIC_AUX_SOFT_CAP, SEMANTIC_BINDINGS_SOFT_CAP,
    SEMANTIC_OCC_SOFT_CAP, SEMANTIC_SCOPES_SOFT_CAP, SEMANTIC_SYMBOLS_SOFT_CAP,
};
use super::super::types::{
    AccessCount, AnnotationOrigin, FactBytesSlice, PACKED_ORIGIN_MAIN, ScopeDepth, ScopeIdx,
    SymbolIdx,
};
use super::dismantle::StringAnnotations;
use super::semantic_qual::{self, QualLookupTables};
use super::semantic_types::{
    ArenaHandleError, BindingIdx, FinalOcc, FinalResKind, ImportPrefixEntry, ModulePrefixText,
    NO_BINDING_IDX, NO_REGION_PARENT, QualHeadBloom, RecordedEntry, RegionIdx, ScopeRegion,
    SemanticAnchor, SemanticScratch, SemanticTarget, SymbolSummary,
};
use super::semantic_visit::{self, RunBuffers, SemanticOut};
use core::cmp::Ordering;
use ruff_python_ast::{AnyNodeRef, Mod, NodeKind as RuffNodeKind, PySourceType, PythonVersion};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SEMANTIC_SUMMARY_EMPTY, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
    SemanticEdge, SemanticSummaryMask, SyntaxFactBytes,
};
use ryo_language::{ByteSpan, Flag, SyntaxProperty};

/// Single-slot inline cache avoiding repeated `FxHashMap` probes on the same AST node.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum LastOccCache {
    /// Cache slot empty.
    Empty,
    /// Last queried `SemanticTarget` was absent from `occurrences`.
    Absent(SemanticTarget),
    /// Last queried `SemanticTarget` resolved to `FinalOcc`.
    Found(SemanticTarget, FinalOcc),
}

/// Outcome of a `PySemantic::lookup_occ` probe.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum OccLookup {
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
    Found(ScopeIdx),
}

/// Closed outcome of classifying a [`SemanticTarget`] into its per-occurrence summary mask.
#[derive(Clone, Copy, Debug)]
pub(in super::super) enum OccSummary {
    /// Target has no recorded binding occurrence.
    Absent,
    /// Target is a binding occurrence with these raised semantic summary bits.
    Present(SemanticSummaryMask),
}

/// Outcome of looking up a [`SymbolSummary`] by typed [`SymbolIdx`].
enum SymbolHit<'a> {
    /// Index out of bounds.
    Missing,
    /// Borrowed symbol summary.
    Found(&'a SymbolSummary),
}

/// Outcome of looking up a per-binding [`AccessCount`] by typed [`BindingIdx`].
enum CountHit {
    /// Index out of bounds.
    Missing,
    /// Recorded access count.
    Found(AccessCount),
}

/// Outcome of looking up a [`ScopeDepth`] by typed [`ScopeIdx`].
enum DepthHit {
    /// Index out of bounds.
    Missing,
    /// Recorded lexical depth.
    Found(ScopeDepth),
}

/// Outcome of looking up a [`SemanticAnchor`] by typed [`BindingIdx`].
enum AnchorHit {
    /// Index out of bounds.
    Missing,
    /// Recorded declaration node anchor.
    Found(SemanticAnchor),
}

/// Look up a `SymbolSummary` by typed `SymbolIdx` without lossy fallbacks.
#[inline]
fn get_symbol(symbols: &[SymbolSummary], sym: SymbolIdx) -> SymbolHit<'_> {
    let Ok(pos) = usize::try_from(sym.0) else {
        return SymbolHit::Missing;
    };
    match symbols.get(pos) {
        Some(entry) => SymbolHit::Found(entry),
        None => SymbolHit::Missing,
    }
}

/// Look up a per-binding `AccessCount` by typed `BindingIdx` without lossy fallbacks.
#[inline]
fn get_site_count(counts: &[AccessCount], bid: BindingIdx) -> CountHit {
    let Ok(pos) = usize::try_from(bid.0) else {
        return CountHit::Missing;
    };
    match counts.get(pos).copied() {
        Some(count) => CountHit::Found(count),
        None => CountHit::Missing,
    }
}

/// Look up a `ScopeDepth` by typed `ScopeIdx` without lossy fallbacks.
#[inline]
fn get_scope_depth(depths: &[ScopeDepth], scope_id: ScopeIdx) -> DepthHit {
    let Ok(pos) = usize::try_from(scope_id.0) else {
        return DepthHit::Missing;
    };
    match depths.get(pos).copied() {
        Some(depth) => DepthHit::Found(depth),
        None => DepthHit::Missing,
    }
}

/// Look up a `SemanticAnchor` by typed `BindingIdx` without lossy fallbacks.
#[inline]
fn get_binding_node(nodes: &[SemanticAnchor], bid: BindingIdx) -> AnchorHit {
    let Ok(pos) = usize::try_from(bid.0) else {
        return AnchorHit::Missing;
    };
    match nodes.get(pos).copied() {
        Some(anchor) => AnchorHit::Found(anchor),
        None => AnchorHit::Missing,
    }
}

/// Lazily built, worker-reusable per-file Python semantic tables (zero interior mutability).
#[derive(Debug)]
pub(in super::super) struct PySemantic {
    /// Lexical nesting depth indexed by `ScopeId::index()`.
    pub(super) scope_depths: Vec<ScopeDepth>,
    /// Preorder-sorted scope regions with parent pointers for O(log S) `ScopeId` lookup.
    pub(super) scope_regions: Vec<ScopeRegion>,
    /// Compact per-symbol summaries.
    pub(in super::super) symbols: Vec<SymbolSummary>,
    /// Flattened additional declaration spans referenced by `SymbolSummary`.
    pub(super) additional_decls: Vec<ByteSpan>,
    /// Per-`BindingId` finalized site read counts (loads + deletes).
    pub(super) site_reads: Vec<AccessCount>,
    /// Per-`BindingId` finalized site value-read counts (loads only).
    pub(super) site_value_reads: Vec<AccessCount>,
    /// Dense `BindingId::index()` -> canonical AST node anchor for O(1) `declaration` lookup.
    pub(super) binding_nodes: Vec<SemanticAnchor>,
    /// Finalized binding occurrences keyed by compact 16-byte `SemanticTarget`.
    pub(in super::super) occurrences: FxHashMap<SemanticTarget, FinalOcc>,
    /// Deduplicated module-prefix strings shared by `import_prefixes` (`O(L)` storage).
    pub(in super::super) module_prefixes: Vec<ModulePrefixText>,
    /// Compact `O(K + L)` interned import prefixes referenced by `FinalOcc::qual_prefix`.
    pub(in super::super) import_prefixes: Vec<ImportPrefixEntry>,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: QualHeadBloom,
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
            qual_head_bloom: QualHeadBloom::EMPTY,
            summary: SEMANTIC_SUMMARY_EMPTY,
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
        self.qual_head_bloom = QualHeadBloom::EMPTY;
        self.summary = SEMANTIC_SUMMARY_EMPTY;
    }

    /// Populate `self` in place with unified semantic, binding, scope, and qualified-name tables.
    pub(in super::super) fn build_into(
        &mut self,
        module: &Mod,
        source_type: PySourceType,
        target_version: PythonVersion,
        annotations: &StringAnnotations,
        scratch: &mut SemanticScratch,
    ) -> Result<(), WalkError> {
        let out = SemanticOut {
            scope_depths: &mut self.scope_depths,
            scope_regions: &mut self.scope_regions,
            symbols: &mut self.symbols,
            additional_decls: &mut self.additional_decls,
            site_reads: &mut self.site_reads,
            site_value_reads: &mut self.site_value_reads,
            binding_nodes: &mut self.binding_nodes,
            occurrences: &mut self.occurrences,
            module_prefixes: &mut self.module_prefixes,
            import_prefixes: &mut self.import_prefixes,
            qual_head_bloom: &mut self.qual_head_bloom,
        };
        match semantic_visit::run_into(
            module,
            source_type,
            target_version,
            annotations,
            RunBuffers { scratch, out },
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
                            | ArenaHandleError::CapacityOverflow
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
    /// (`SEMANTIC_SUMMARY_EMPTY` collects every recorded occurrence).
    pub(in super::super) fn collect_filtered_occurrence_spans(
        &self,
        required_bit: SemanticSummaryMask,
    ) -> Vec<ByteSpan> {
        let mut spans = Vec::with_capacity(self.occurrences.len());
        for (&target, &occ) in &self.occurrences {
            let mask = classify_occ(&self.symbols, &self.site_reads, &self.site_value_reads, occ);
            let include =
                required_bit == SEMANTIC_SUMMARY_EMPTY || (mask.0 | required_bit.0) == mask.0;
            if include {
                spans.push(ByteSpan {
                    start: target.span.span.start,
                    end: target.span.span.end,
                });
            }
        }
        spans.sort_unstable_by(|left, right| {
            left.start
                .cmp(&right.start)
                .then_with(|| left.end.cmp(&right.end))
        });
        spans.dedup();
        spans
    }

    /// Classify `target` into its [`OccSummary`] without exposing internal occurrence records.
    #[inline]
    pub(in super::super) fn classify_target(&self, target: SemanticTarget) -> OccSummary {
        match self.occurrences.get(&target) {
            Some(&occ) => OccSummary::Present(classify_occ(
                &self.symbols,
                &self.site_reads,
                &self.site_value_reads,
                occ,
            )),
            None => OccSummary::Absent,
        }
    }

    /// Populate `self.summary` across all recorded occurrences once semantic tables are built.
    fn compute_summary(&mut self, recorded: &[RecordedEntry]) {
        let mut summary = SEMANTIC_SUMMARY_EMPTY.0;
        for &RecordedEntry { target: key, .. } in recorded {
            if let Some(&occ) = self.occurrences.get(&key) {
                summary |=
                    classify_occ(&self.symbols, &self.site_reads, &self.site_value_reads, occ).0;
            }
        }
        self.summary = SemanticSummaryMask(summary);
    }

    /// Pure `&self` lookup of `FinalOcc` for `target` in `self.occurrences`.
    #[inline]
    pub(in super::super) fn lookup_occ(&self, target: SemanticTarget) -> OccLookup {
        match self.occurrences.get(&target) {
            Some(&occ) => OccLookup::Found(occ),
            None => OccLookup::Absent,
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
        let start = key.span.span.start;
        let end = key.span.span.end;
        let pos = self.scope_regions.partition_point(|reg| {
            reg.origin.cmp(&origin).then_with(|| reg.start.cmp(&start)) != Ordering::Greater
        });
        if let Some(last_idx) = pos.checked_sub(1)
            && let Ok(raw_last) = u32::try_from(last_idx)
        {
            let mut cur = RegionIdx(raw_last);
            while cur != NO_REGION_PARENT {
                let Ok(cur_pos) = usize::try_from(cur.0) else {
                    break;
                };
                let Some(&reg) = self.scope_regions.get(cur_pos) else {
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
        if origin == PACKED_ORIGIN_MAIN {
            ScopeLookup::Found(ScopeIdx(0))
        } else {
            ScopeLookup::Absent
        }
    }

    /// Borrow the read-only lookup bundle for lazy qualified-name resolution.
    #[inline]
    fn qual_tables(&self) -> QualLookupTables<'_> {
        QualLookupTables {
            occurrences: &self.occurrences,
            module_prefixes: &self.module_prefixes,
            import_prefixes: &self.import_prefixes,
            qual_head_bloom: &self.qual_head_bloom,
        }
    }

    /// Resolve `SyntaxProperty::QualifiedName` directly into inline-capable `SyntaxFactBytes`.
    #[inline]
    pub(in super::super) fn qualified_name_fact_bytes(
        &self,
        ast: AnyNodeRef<'_>,
        origin: AnnotationOrigin,
    ) -> SyntaxFactBytes<'static> {
        let tables = self.qual_tables();
        semantic_qual::resolve_ast_qualified_fact_bytes(ast, origin, &tables)
    }

    /// Resolve `SyntaxProperty::BindingKind` into borrowed static UTF-8 bytes without closures.
    #[inline]
    pub(in super::super) fn binding_kind_bytes_for_occ(
        &self,
        occ: OccLookup,
    ) -> FactBytesSlice<'static> {
        let OccLookup::Found(occ) = occ else {
            return FactBytesSlice::Absent;
        };
        match occ.res_kind {
            FinalResKind::Symbol => match get_symbol(&self.symbols, occ.symbol) {
                SymbolHit::Found(sym) => FactBytesSlice::Found(ByteSlice::from(
                    <&'static str>::from(sym.kind).as_bytes(),
                )),
                SymbolHit::Missing => FactBytesSlice::Absent,
            },
            FinalResKind::ExternalGlobal => {
                FactBytesSlice::Found(ByteSlice::from(KIND_GLOBAL.as_bytes()))
            }
            FinalResKind::Builtin | FinalResKind::Unbound => FactBytesSlice::Absent,
        }
    }

    /// Answer `SyntaxProperty::QualifiedName` lazily for `ExprName` / `ExprAttribute`.
    pub(in super::super) fn qualified_name(
        &self,
        ast: AnyNodeRef<'_>,
        origin: AnnotationOrigin,
    ) -> SyntaxValue {
        let tables = self.qual_tables();
        semantic_qual::resolve_ast_qualified(ast, origin, &tables)
    }

    /// Resolve a pure O(1) semantic edge (`Declaration` or `Shadowed`) from a cached [`OccLookup`].
    pub(in super::super) fn semantic_anchor_for_occ(
        &self,
        occ: OccLookup,
        edge: SemanticEdge,
    ) -> SemanticAnchor {
        let OccLookup::Found(occ) = occ else {
            return SemanticAnchor::Absent;
        };
        if occ.res_kind != FinalResKind::Symbol {
            return SemanticAnchor::Absent;
        }
        let SymbolHit::Found(sym) = get_symbol(&self.symbols, occ.symbol) else {
            return SemanticAnchor::Absent;
        };
        match edge {
            SemanticEdge::Declaration => {
                if occ.bid != NO_BINDING_IDX
                    && let AnchorHit::Found(SemanticAnchor::Found(node)) =
                        get_binding_node(&self.binding_nodes, occ.bid)
                {
                    return SemanticAnchor::Found(node);
                }
                sym.primary_node
            }
            SemanticEdge::Shadowed => sym.shadowed_node,
        }
    }

    /// Answer a `Binding*` or `ScopeId` property from a pre-looked-up [`OccLookup`] and `target`.
    pub(in super::super) fn query_for_occ(
        &self,
        occ: OccLookup,
        target: SemanticTarget,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        if property == SyntaxProperty::ScopeId {
            return match self.lookup_scope(target) {
                ScopeLookup::Found(sid) => SyntaxValue::Number(i64::from(sid.0).into()),
                ScopeLookup::Absent => SyntaxValue::Absent,
            };
        }
        let OccLookup::Found(occ) = occ else {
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
        let SymbolHit::Found(sym) = get_symbol(&self.symbols, occ.symbol) else {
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
            return SyntaxValue::BindingState(if sym.additional_len.0 == 0 {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            });
        }
        if property == SyntaxProperty::BindingReads {
            let count = if occ.use_site_reads == Flag::Raised && occ.bid != NO_BINDING_IDX {
                match get_site_count(&self.site_reads, occ.bid) {
                    CountHit::Found(site_count) => site_count,
                    CountHit::Missing => return SyntaxValue::Absent,
                }
            } else {
                sym.reads
            };
            return SyntaxValue::Number(i64::from(count.0).into());
        }
        if property == SyntaxProperty::BindingValueReads {
            let count = if occ.use_site_reads == Flag::Raised && occ.bid != NO_BINDING_IDX {
                match get_site_count(&self.site_value_reads, occ.bid) {
                    CountHit::Found(site_count) => site_count,
                    CountHit::Missing => return SyntaxValue::Absent,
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
            return match get_scope_depth(&self.scope_depths, sym.scope_id) {
                DepthHit::Found(depth) => SyntaxValue::Number(i64::from(depth.0).into()),
                DepthHit::Missing => SyntaxValue::Absent,
            };
        }
        if property == SyntaxProperty::BindingDeclaration {
            let Ok(add_start) = usize::try_from(sym.additional_start.0) else {
                return SyntaxValue::Absent;
            };
            let Ok(add_len) = usize::try_from(sym.additional_len.0) else {
                return SyntaxValue::Absent;
            };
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

/// Classify one finalized occurrence into its exact [`SemanticSummaryMask`] bits.
fn classify_occ(
    symbols: &[SymbolSummary],
    site_reads: &[AccessCount],
    site_value_reads: &[AccessCount],
    occ: FinalOcc,
) -> SemanticSummaryMask {
    let mut mask = SEMANTIC_SUMMARY_EMPTY.0;
    if occ.res_kind == FinalResKind::Unbound {
        return SemanticSummaryMask(mask | SEMANTIC_SUMMARY_HAS_UNBOUND_NAME.0);
    }
    if occ.res_kind != FinalResKind::Symbol {
        return SemanticSummaryMask(mask);
    }
    let Ok(sym_pos) = usize::try_from(occ.symbol.0) else {
        return SemanticSummaryMask(mask);
    };
    let Some(sym) = symbols.get(sym_pos) else {
        return SemanticSummaryMask(mask);
    };
    let reads = if occ.use_site_reads == Flag::Raised && occ.bid != NO_BINDING_IDX {
        match usize::try_from(occ.bid.0) {
            Ok(pos) => site_reads.get(pos).copied(),
            Err(_) => None,
        }
    } else {
        Some(sym.reads)
    };
    let value_reads = if occ.use_site_reads == Flag::Raised && occ.bid != NO_BINDING_IDX {
        match usize::try_from(occ.bid.0) {
            Ok(pos) => site_value_reads.get(pos).copied(),
            Err(_) => None,
        }
    } else {
        Some(sym.value_reads)
    };
    if let Some(count) = reads {
        if count.0 == 0_u32 {
            mask |= SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING.0;
            if sym.writes.0 > 0_u32 {
                mask |= SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ.0;
            }
        } else if count.0 == 1_u32 {
            mask |= SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING.0;
        } else {
            // Two or more reads.
        }
    }
    if let Some(count) = value_reads
        && count.0 == 0_u32
    {
        mask |= SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING.0;
    }
    if sym.additional_len.0 > 0_u32 {
        mask |= SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING.0;
    }
    if matches!(sym.shadowed_node, SemanticAnchor::Found(_)) {
        mask |= SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0;
    }
    SemanticSummaryMask(mask)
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
