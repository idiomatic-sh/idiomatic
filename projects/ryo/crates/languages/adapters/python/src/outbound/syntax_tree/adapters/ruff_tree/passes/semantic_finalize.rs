//! In-place finalization pass aggregating [`SemanticArena`] into compact reusable [`PySemantic`] tables.

use super::super::types::{AccessCount, DeclKind, IdentSlice, ScopeDepth, ScopeIdx, SymbolIdx};
use super::semantic::{
    BindingTarget, FinalOcc, FinalResKind, LastOccCache, NO_BINDING_IDX, SymbolSummary,
};
use super::semantic_arena::SemanticArena;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, BindingIdx, BranchAlias, NO_REGION_PARENT,
    OccResolution, OptBinding, QualPrefix, RecordedOcc, ScopeRegion, SemanticAnchor,
    SemanticTarget,
};
use core::cell::Cell;
use core::cmp::Reverse;
use ruff_python_semantic::{BindingId, ScopeId};
use rustc_hash::FxHashMap;
use ryo_language::{ByteSpan, Flag};

/// Mutable destination buffers owned by reusable [`PySemantic`].
pub(super) struct FinalizeOut<'a> {
    /// Lexical nesting depth per scope.
    pub(super) scope_depths: &'a mut Vec<ScopeDepth>,
    /// Contiguous scope-span regions to sort and link with parent indices.
    pub(super) scope_regions: &'a mut Vec<ScopeRegion>,
    /// Compact per-symbol summaries.
    pub(super) symbols: &'a mut Vec<SymbolSummary>,
    /// Flattened additional declaration spans referenced by `SymbolSummary`.
    pub(super) additional_decls: &'a mut Vec<ByteSpan>,
    /// Per-`BindingId` finalized site read counts (loads + deletes).
    pub(super) site_reads: &'a mut Vec<AccessCount>,
    /// Per-`BindingId` finalized site value-read counts (loads only).
    pub(super) site_value_reads: &'a mut Vec<AccessCount>,
    /// Dense `BindingId::index()` -> canonical AST node anchor.
    pub(super) binding_nodes: &'a mut Vec<SemanticAnchor>,
    /// Compact finalized occurrence table keyed by 16-byte `SemanticTarget`.
    pub(super) occurrences_map: &'a mut FxHashMap<SemanticTarget, FinalOcc>,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: &'a mut [u64; 4],
    /// Inline 1-slot occurrence cache to reset.
    pub(super) last_occ: &'a Cell<LastOccCache>,
}

/// Reusable scratch slices borrowed from [`SemanticScratch`] during finalization.
pub(super) struct FinalizeScratch<'a> {
    /// Mapping from `BindingId::index()` to its finalized `BindingTarget`.
    pub(super) targets: &'a mut Vec<BindingTarget>,
    /// Reversed shadowed-binding chain for one name in one scope.
    pub(super) chain: &'a mut Vec<BindingId>,
    /// Concrete declaration bindings in source order.
    pub(super) decl_bids: &'a mut Vec<BindingId>,
    /// Non-global deletion bindings in source order.
    pub(super) deletion_bid: &'a mut Vec<BindingId>,
    /// Active ancestor stack for linking `ScopeRegion::parent` indices.
    pub(super) region_stack: &'a mut Vec<u32>,
}

/// Whether a lexical symbol chain includes any `del` binding in its owning scope.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeletionStatus {
    /// No `del` binding occurred in the symbol's chain.
    Undeleted,
    /// At least one `del` binding occurred in the symbol's chain.
    Deleted,
}

/// Classify a binding chain into declaration bindings, local deletion bindings, and deletion status.
fn classify_binding_chain(
    arena: &SemanticArena<'_, '_>,
    sid: ScopeId,
    chain: &[BindingId],
    decl_bids: &mut Vec<BindingId>,
    deletion_bid: &mut Vec<BindingId>,
) -> Result<DeletionStatus, ArenaHandleError> {
    decl_bids.clear();
    deletion_bid.clear();
    let mut status = DeletionStatus::Undeleted;
    for &bid in chain {
        let binding = arena.binding(bid)?;
        if semantic_types::is_decl_binding(binding.kind) == Flag::Raised
            && binding.is_global() == Flag::Lowered
            && binding.is_nonlocal() == Flag::Lowered
        {
            decl_bids.push(bid);
        } else if matches!(binding.kind, ArenaBindingKind::Deletion) {
            status = DeletionStatus::Deleted;
            if !sid.is_global() {
                deletion_bid.push(bid);
            }
        } else {
            // Proxy bindings are resolved in the proxy pass.
        }
    }
    Ok(status)
}

/// Aggregate all binding chains owned by one lexical scope `sid` into `out` and `scratch.targets`.
fn build_scope_symbols(
    arena: &SemanticArena<'_, '_>,
    scope_idx: u32,
    sid: ScopeId,
    scratch: &mut FinalizeScratch<'_>,
    out: &mut FinalizeOut<'_>,
) -> Result<(), ArenaHandleError> {
    let scope_kind = arena.scope_kind(sid)?;
    for (name, head_bid) in arena.scope_bindings(sid) {
        debug_assert!(!name.is_empty(), "bound identifier must be non-empty");
        scratch.chain.clear();
        scratch.chain.extend(arena.shadowed_bindings(head_bid));
        scratch.chain.reverse();
        let deletion_status = classify_binding_chain(
            arena,
            sid,
            scratch.chain,
            scratch.decl_bids,
            scratch.deletion_bid,
        )?;
        if scratch.decl_bids.is_empty() {
            if let Some(&del_bid) = scratch.deletion_bid.first() {
                push_deletion_symbol(
                    arena,
                    del_bid,
                    ScopeIdx(scope_idx),
                    scratch.targets,
                    out.symbols,
                )?;
            }
            continue;
        }
        push_decl_symbol(
            arena,
            DeclSymbolInput {
                decl_bids: scratch.decl_bids,
                scope_id: ScopeIdx(scope_idx),
                scope_kind,
                deletion_status,
                site_reads: out.site_reads,
                site_value_reads: out.site_value_reads,
            },
            scratch.targets,
            out.symbols,
            out.additional_decls,
        )?;
    }
    Ok(())
}

/// Borrowed per-symbol metadata passed into [`push_decl_symbol`].
#[derive(Clone, Copy)]
struct DeclSymbolInput<'a> {
    /// Concrete declaration bindings in source order.
    decl_bids: &'a [BindingId],
    /// Owning lexical scope ordinal.
    scope_id: ScopeIdx,
    /// Owning lexical scope kind.
    scope_kind: semantic_types::ArenaScopeKind,
    /// Whether any `del` binding occurred in the chain.
    deletion_status: DeletionStatus,
    /// Finalized all-reference site counts.
    site_reads: &'a [AccessCount],
    /// Finalized value-load site counts.
    site_value_reads: &'a [AccessCount],
}

/// Finalize one non-empty declaration binding chain into a compact `SymbolSummary`.
fn push_decl_symbol(
    arena: &SemanticArena<'_, '_>,
    input: DeclSymbolInput<'_>,
    targets: &mut [BindingTarget],
    symbols: &mut Vec<SymbolSummary>,
    additional_decls: &mut Vec<ByteSpan>,
) -> Result<(), ArenaHandleError> {
    let DeclSymbolInput {
        decl_bids,
        scope_id,
        scope_kind,
        deletion_status,
        site_reads,
        site_value_reads,
    } = input;
    let Some(&first_bid) = decl_bids.first() else {
        return Ok(());
    };
    let first = arena.binding(first_bid)?;
    let sym_idx = SymbolIdx(u32::try_from(symbols.len()).unwrap_or(u32::MAX));
    let add_start = u32::try_from(additional_decls.len()).unwrap_or(u32::MAX);
    let mut total_reads = 0_u32;
    let mut total_value_reads = 0_u32;
    let mut total_writes = 0_u32;
    for (pos, &bid) in decl_bids.iter().enumerate() {
        let binding = arena.binding(bid)?;
        let reads = site_reads
            .get(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?
            .0;
        let val_reads = site_value_reads
            .get(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?
            .0;
        total_reads = total_reads.saturating_add(reads);
        total_value_reads = total_value_reads.saturating_add(val_reads);
        if pos > 0 {
            additional_decls.push(semantic_types::span_of(binding.range));
            total_writes = total_writes.saturating_add(1);
        }
        total_writes = total_writes.saturating_add(binding.extra_writes);
        let slot = targets
            .get_mut(bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        *slot = BindingTarget::Symbol(sym_idx);
    }
    let add_len = u32::try_from(additional_decls.len())
        .unwrap_or(u32::MAX)
        .saturating_sub(add_start);
    let undeleted = match deletion_status {
        DeletionStatus::Deleted => Flag::Lowered,
        DeletionStatus::Undeleted => Flag::Raised,
    };
    symbols.push(SymbolSummary {
        primary: semantic_types::span_of(first.range),
        primary_node: first.decl_node,
        shadowed_node: SemanticAnchor::Absent,
        additional_start: add_start,
        additional_len: add_len,
        kind: semantic_types::map_decl_kind(first, scope_kind),
        scope_id,
        reads: AccessCount(total_reads),
        value_reads: AccessCount(total_value_reads),
        writes: AccessCount(total_writes),
        primary_bid: BindingIdx::from(first_bid),
        undeleted,
    });
    Ok(())
}

/// Record a deletion-only local symbol placeholder when a scope deletes an unbound local name.
fn push_deletion_symbol(
    arena: &SemanticArena<'_, '_>,
    del_bid: BindingId,
    scope_id: ScopeIdx,
    targets: &mut [BindingTarget],
    symbols: &mut Vec<SymbolSummary>,
) -> Result<(), ArenaHandleError> {
    let sym_idx = SymbolIdx(u32::try_from(symbols.len()).unwrap_or(u32::MAX));
    let del = arena.binding(del_bid)?;
    let slot = targets
        .get_mut(del_bid.index())
        .ok_or(ArenaHandleError::InvalidBinding(del_bid))?;
    *slot = BindingTarget::Symbol(sym_idx);
    symbols.push(SymbolSummary {
        primary: semantic_types::span_of(del.range),
        primary_node: del.decl_node,
        shadowed_node: SemanticAnchor::Absent,
        additional_start: 0,
        additional_len: 0,
        kind: DeclKind::Variable,
        scope_id,
        reads: AccessCount(0),
        value_reads: AccessCount(0),
        writes: AccessCount(0),
        primary_bid: BindingIdx::from(del_bid),
        undeleted: Flag::Lowered,
    });
    Ok(())
}

/// Closed outcome of locating the first concrete `SymbolIdx` along a scope binding chain.
#[derive(Clone, Copy)]
enum SymbolHit {
    /// Binding chain contains no lexical symbol.
    Absent,
    /// First lexical symbol found in the chain.
    Found(SymbolIdx),
}

/// Find the first concrete lexical symbol in `head_bid`'s shadowed binding chain.
fn first_symbol_in_chain(
    arena: &SemanticArena<'_, '_>,
    head_bid: BindingId,
    targets: &[BindingTarget],
) -> Result<SymbolHit, ArenaHandleError> {
    for bid in arena.shadowed_bindings(head_bid) {
        let target = targets
            .get(bid.index())
            .copied()
            .ok_or(ArenaHandleError::InvalidBinding(bid))?;
        if let BindingTarget::Symbol(sym_idx) = target {
            return Ok(SymbolHit::Found(sym_idx));
        }
    }
    Ok(SymbolHit::Absent)
}

/// Populate `shadowed_node` on all symbols declared directly inside one scope `sid`.
fn populate_scope_shadowed_nodes(
    arena: &SemanticArena<'_, '_>,
    sid: ScopeId,
    targets: &[BindingTarget],
    symbols: &mut [SymbolSummary],
) -> Result<(), ArenaHandleError> {
    for (name, head_bid) in arena.scope_bindings(sid) {
        let SymbolHit::Found(sym_idx) = first_symbol_in_chain(arena, head_bid, targets)? else {
            continue;
        };
        if let OptBinding::Some(outer_bid) =
            semantic_types::find_shadowed_enclosing(arena, sid, IdentSlice(name))?
        {
            let outer_target = targets
                .get(outer_bid.index())
                .copied()
                .ok_or(ArenaHandleError::InvalidBinding(outer_bid))?;
            if let BindingTarget::Symbol(outer_sym) = outer_target
                && outer_sym != sym_idx
                && let Some(SemanticAnchor::Found(outer_node)) = symbols
                    .get(usize::try_from(outer_sym.0).unwrap_or(usize::MAX))
                    .map(|sym| sym.primary_node)
                && let Some(inner_sym) =
                    symbols.get_mut(usize::try_from(sym_idx.0).unwrap_or(usize::MAX))
            {
                inner_sym.shadowed_node = SemanticAnchor::Found(outer_node);
            }
        }
    }
    Ok(())
}

/// Populate `shadowed_node` on all symbols declared directly inside inner scopes `1..N`.
fn populate_shadowed_nodes(
    arena: &SemanticArena<'_, '_>,
    targets: &[BindingTarget],
    symbols: &mut [SymbolSummary],
) -> Result<(), ArenaHandleError> {
    for scope_idx in 1..arena.scopes.len() {
        let Ok(raw_sid) = u32::try_from(scope_idx) else {
            break;
        };
        populate_scope_shadowed_nodes(arena, ScopeId::from_u32(raw_sid), targets, symbols)?;
    }
    Ok(())
}

/// Mark direct non-symbol bindings (external globals, implicit cells, deletions, exception unbinds)
/// before resolving `global`/`nonlocal` proxies so proxy targets are order-independent.
fn mark_direct_non_symbol_targets(arena: &SemanticArena<'_, '_>, targets: &mut [BindingTarget]) {
    for (idx, binding) in arena.bindings.iter().enumerate() {
        let Some(slot) = targets.get_mut(idx) else {
            continue;
        };
        if !matches!(*slot, BindingTarget::Unresolved) {
            continue;
        }
        match binding.kind {
            ArenaBindingKind::Global(OptBinding::None) => *slot = BindingTarget::ExternalGlobal,
            ArenaBindingKind::DunderClassCell => *slot = BindingTarget::ImplicitBuiltin,
            ArenaBindingKind::Deletion | ArenaBindingKind::UnboundException(_) => {
                *slot = BindingTarget::DeletedUnbound;
            }
            ArenaBindingKind::Global(OptBinding::Some(_))
            | ArenaBindingKind::Nonlocal(_)
            | ArenaBindingKind::Annotation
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
            | ArenaBindingKind::BoundException => {}
        }
    }
}

/// Resolve `global`/`nonlocal` proxy bindings and propagate their read/write counts to target symbols.
fn resolve_shadowed_and_proxies(
    arena: &SemanticArena<'_, '_>,
    site_reads: &[AccessCount],
    site_value_reads: &[AccessCount],
    directive_targets: &FxHashMap<BindingIdx, BindingId>,
    targets: &mut [BindingTarget],
    symbols: &mut [SymbolSummary],
) -> Result<(), ArenaHandleError> {
    populate_shadowed_nodes(arena, targets, symbols)?;
    mark_direct_non_symbol_targets(arena, targets);

    for (idx, binding) in arena.bindings.iter().enumerate() {
        if !matches!(targets.get(idx).copied(), Some(BindingTarget::Unresolved)) {
            continue;
        }
        match binding.kind {
            ArenaBindingKind::Global(OptBinding::Some(target))
            | ArenaBindingKind::Nonlocal(target) => {
                let resolved = targets
                    .get(target.index())
                    .copied()
                    .ok_or(ArenaHandleError::InvalidBinding(target))?;
                if let Some(slot) = targets.get_mut(idx) {
                    *slot = resolved;
                }
            }
            ArenaBindingKind::Global(OptBinding::None)
            | ArenaBindingKind::DunderClassCell
            | ArenaBindingKind::Deletion
            | ArenaBindingKind::UnboundException(_) => {}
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
            | ArenaBindingKind::BoundException => {
                let bidx = BindingIdx(u32::try_from(idx).unwrap_or(u32::MAX));
                if let Some(&target) = directive_targets.get(&bidx) {
                    let target_slot = targets
                        .get(target.index())
                        .copied()
                        .ok_or(ArenaHandleError::InvalidBinding(target))?;
                    if let Some(slot) = targets.get_mut(idx) {
                        *slot = target_slot;
                    }
                    if let BindingTarget::Symbol(symbol) = target_slot
                        && let Some(sym) =
                            symbols.get_mut(usize::try_from(symbol.0).unwrap_or(usize::MAX))
                    {
                        sym.writes.0 = sym.writes.0.saturating_add(1);
                        let reads = site_reads.get(idx).map_or(0, |count| count.0);
                        let val_reads = site_value_reads.get(idx).map_or(0, |count| count.0);
                        sym.reads.0 = sym.reads.0.saturating_add(reads);
                        sym.value_reads.0 = sym.value_reads.0.saturating_add(val_reads);
                    }
                }
            }
        }
    }

    for (idx, binding) in arena.bindings.iter().enumerate() {
        if binding.extra_writes > 0 {
            let bidx = BindingIdx(u32::try_from(idx).unwrap_or(u32::MAX));
            if let Some(&target) = directive_targets.get(&bidx) {
                let target_slot = targets
                    .get(target.index())
                    .copied()
                    .ok_or(ArenaHandleError::InvalidBinding(target))?;
                if let BindingTarget::Symbol(symbol) = target_slot
                    && let Some(sym) =
                        symbols.get_mut(usize::try_from(symbol.0).unwrap_or(usize::MAX))
                {
                    sym.writes.0 = sym.writes.0.saturating_add(binding.extra_writes);
                }
            }
        }
    }
    Ok(())
}

/// Pop any regions from `stack` that do not enclose `cur`.
fn pop_closed_regions(regions: &[ScopeRegion], cur: ScopeRegion, stack: &mut Vec<u32>) {
    while let Some(&top_idx) = stack.last() {
        let top_pos = usize::try_from(top_idx).unwrap_or(usize::MAX);
        let keep = regions
            .get(top_pos)
            .is_some_and(|top| top.origin == cur.origin && top.end >= cur.end);
        if keep {
            break;
        }
        let popped = stack.pop();
        debug_assert!(popped.is_some(), "non-empty region stack popped");
    }
}

/// Sort `regions` into preorder nesting order in O(S log S), then link each region's `parent` index in O(S).
fn finalize_scope_regions(regions: &mut [ScopeRegion], stack: &mut Vec<u32>) {
    if regions.is_empty() {
        return;
    }
    regions
        .sort_unstable_by_key(|reg| (reg.origin.sort_key(), reg.start, Reverse(reg.end), reg.seq));
    stack.clear();
    for idx in 0..regions.len() {
        let Some(&cur) = regions.get(idx) else {
            break;
        };
        pop_closed_regions(regions, cur, stack);
        let parent = stack.last().copied().unwrap_or(NO_REGION_PARENT);
        if let Some(slot) = regions.get_mut(idx) {
            slot.parent = parent;
        }
        if let Ok(raw_idx) = u32::try_from(idx) {
            stack.push(raw_idx);
        }
    }
}

/// Populate reusable `PySemantic` tables in place from the completed `SemanticArena`.
pub(super) fn finalize_into(
    arena: &SemanticArena<'_, '_>,
    raw_occurrences: &[(SemanticTarget, RecordedOcc)],
    directive_targets: &FxHashMap<BindingIdx, BindingId>,
    branch_aliases: &[BranchAlias],
    qual_head_bloom: [u64; 4],
    mut scratch: FinalizeScratch<'_>,
    out: &mut FinalizeOut<'_>,
) -> Result<(), ArenaHandleError> {
    semantic_types::compute_scope_depths(arena, out.scope_depths)?;
    finalize_scope_regions(out.scope_regions, scratch.region_stack);

    let binding_count = arena.bindings.len();
    out.site_reads.clear();
    out.site_reads.reserve(binding_count);
    out.site_value_reads.clear();
    out.site_value_reads.reserve(binding_count);
    out.binding_nodes.clear();
    out.binding_nodes.reserve(binding_count);
    for binding in arena.bindings.iter() {
        out.site_reads.push(AccessCount(binding.all_reads));
        out.site_value_reads.push(AccessCount(binding.value_reads));
        out.binding_nodes.push(binding.decl_node);
    }
    for &BranchAlias { older, newer } in branch_aliases.iter().rev() {
        let add_all = out
            .site_reads
            .get(newer.index())
            .ok_or(ArenaHandleError::InvalidBinding(newer))?
            .0;
        let older_all = out
            .site_reads
            .get_mut(older.index())
            .ok_or(ArenaHandleError::InvalidBinding(older))?;
        older_all.0 = older_all.0.saturating_add(add_all);
        let add_val = out
            .site_value_reads
            .get(newer.index())
            .ok_or(ArenaHandleError::InvalidBinding(newer))?
            .0;
        let older_val = out
            .site_value_reads
            .get_mut(older.index())
            .ok_or(ArenaHandleError::InvalidBinding(older))?;
        older_val.0 = older_val.0.saturating_add(add_val);
    }

    scratch.targets.clear();
    scratch
        .targets
        .resize(binding_count, BindingTarget::Unresolved);
    out.symbols.clear();
    out.additional_decls.clear();
    for scope_idx in 0..arena.scopes.len() {
        let Ok(raw_sid) = u32::try_from(scope_idx) else {
            break;
        };
        let sid = ScopeId::from_u32(raw_sid);
        build_scope_symbols(arena, raw_sid, sid, &mut scratch, out)?;
    }
    resolve_shadowed_and_proxies(
        arena,
        out.site_reads,
        out.site_value_reads,
        directive_targets,
        scratch.targets,
        out.symbols,
    )?;

    out.occurrences_map.clear();
    out.occurrences_map.reserve(raw_occurrences.len());
    for &(key, rec) in raw_occurrences {
        let final_occ = resolve_recorded_occ(rec, arena, scratch.targets)?;
        out.occurrences_map.extend([(key, final_occ)]);
    }
    *out.qual_head_bloom = qual_head_bloom;
    out.last_occ.set(LastOccCache::Empty);
    Ok(())
}

/// Convert one raw `RecordedOcc` into a compact 16-byte `FinalOcc`.
#[inline]
fn resolve_recorded_occ(
    rec: RecordedOcc,
    arena: &SemanticArena<'_, '_>,
    targets: &[BindingTarget],
) -> Result<FinalOcc, ArenaHandleError> {
    Ok(match rec.resolution {
        OccResolution::Binding(bid) | OccResolution::DeletedGlobalBuiltin(bid) => {
            let deleted_builtin = matches!(rec.resolution, OccResolution::DeletedGlobalBuiltin(_));
            let qual_prefix = if deleted_builtin {
                QualPrefix::BUILTIN
            } else if rec.qual_eligible == Flag::Lowered {
                QualPrefix::NONE
            } else {
                arena.binding(bid)?.qual_prefix
            };
            let Ok(raw_bid) = u32::try_from(bid.index()) else {
                return Err(ArenaHandleError::InvalidBinding(bid));
            };
            let target = targets
                .get(bid.index())
                .copied()
                .ok_or(ArenaHandleError::InvalidBinding(bid))?;
            match target {
                BindingTarget::Symbol(symbol) => FinalOcc {
                    symbol: symbol.0,
                    bid: raw_bid,
                    qual_prefix,
                    res_kind: FinalResKind::Symbol,
                    access: rec.access,
                    use_site_reads: rec.use_site_reads,
                },
                BindingTarget::ExternalGlobal => FinalOcc {
                    symbol: 0,
                    bid: NO_BINDING_IDX,
                    qual_prefix,
                    res_kind: FinalResKind::ExternalGlobal,
                    access: rec.access,
                    use_site_reads: Flag::Lowered,
                },
                BindingTarget::ImplicitBuiltin => FinalOcc {
                    symbol: 0,
                    bid: NO_BINDING_IDX,
                    qual_prefix: QualPrefix::NONE,
                    res_kind: FinalResKind::Builtin,
                    access: rec.access,
                    use_site_reads: Flag::Lowered,
                },
                BindingTarget::DeletedUnbound => FinalOcc {
                    symbol: 0,
                    bid: NO_BINDING_IDX,
                    qual_prefix,
                    res_kind: FinalResKind::Unbound,
                    access: rec.access,
                    use_site_reads: Flag::Lowered,
                },
                BindingTarget::Unresolved => {
                    return Err(ArenaHandleError::UnresolvedBinding(bid));
                }
            }
        }
        OccResolution::Builtin => FinalOcc {
            symbol: 0,
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::BUILTIN,
            res_kind: FinalResKind::Builtin,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
        OccResolution::UnboundDeletedBuiltin => FinalOcc {
            symbol: 0,
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::BUILTIN,
            res_kind: FinalResKind::Unbound,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
        OccResolution::ExternalGlobal => FinalOcc {
            symbol: 0,
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::NONE,
            res_kind: FinalResKind::ExternalGlobal,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
        OccResolution::Unbound => FinalOcc {
            symbol: 0,
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::NONE,
            res_kind: FinalResKind::Unbound,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
    })
}
