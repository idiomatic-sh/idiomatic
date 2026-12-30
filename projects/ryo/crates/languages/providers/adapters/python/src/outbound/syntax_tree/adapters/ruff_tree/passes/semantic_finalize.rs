//! In-place finalization pass aggregating [`SemanticArena`] into compact reusable semantic tables.

use super::super::constants::SEMANTIC_AUX_SOFT_CAP;
use super::super::types::{AccessCount, DeclKind, ScopeDepth, ScopeIdx, SymbolIdx};
use super::semantic_arena::SemanticArena;
use super::semantic_arena_resolve;
use super::semantic_types::{
    self, ArenaBindingKind, ArenaHandleError, ArenaScopeKind, BindingIdx, BindingTarget,
    BranchAlias, DeclCount, DeclOffset, FinalOcc, FinalResKind, NO_BINDING_IDX, NO_REGION_PARENT,
    OccResolution, OptBinding, QualHeadBloom, QualPrefix, RecordedEntry, RecordedOcc, RegionIdx,
    ScopeRegion, SemanticAnchor, SemanticTarget, SymbolSummary,
};
use ruff_python_semantic::{BindingId, ScopeId};
use rustc_hash::FxHashMap;
use ryo_language::{ByteSpan, Flag};

/// Mutable destination buffers owned by reusable `PySemantic`.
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
    pub(super) qual_head_bloom: &'a mut QualHeadBloom,
}

/// Reusable scratch slices borrowed from `SemanticScratch` during finalization.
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
    pub(super) region_stack: &'a mut Vec<RegionIdx>,
}

/// Combined mutable scratch and destination buffers passed into [`finalize_into`].
pub(super) struct FinalizeTarget<'out, 'sc> {
    /// Reusable per-file scratch buffers.
    pub(super) scratch: FinalizeScratch<'sc>,
    /// Reusable output tables owned by `PySemantic`.
    pub(super) out: FinalizeOut<'out>,
}

/// Whether a lexical symbol chain includes any `del` binding in its owning scope.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeletionStatus {
    /// No `del` binding occurred in the symbol's chain.
    Undeleted,
    /// At least one `del` binding occurred in the symbol's chain.
    Deleted,
}

/// Closed outcome of locating the first concrete `SymbolIdx` along a scope binding chain.
#[derive(Clone, Copy)]
enum SymbolHit {
    /// Binding chain contains no lexical symbol.
    Absent,
    /// First lexical symbol found in the chain.
    Found(SymbolIdx),
}

/// Outcome of looking up one finalized `SymbolSummary` by typed `SymbolIdx`.
enum SymbolSlot<'a> {
    /// No summary exists at that index.
    Missing,
    /// Borrowed summary entry.
    Found(&'a SymbolSummary),
}

/// Outcome of mutably looking up one finalized `SymbolSummary` by typed `SymbolIdx`.
enum SymbolSlotMut<'a> {
    /// No summary exists at that index.
    Missing,
    /// Mutable summary entry.
    Found(&'a mut SymbolSummary),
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

/// Cohesive finalization state bundling read-only arena inputs with co-mutated scratch and outputs.
struct Finalizer<'a, 'out, 'sc, 'ast, 's> {
    /// Completed flat scope and binding arena.
    arena: &'a SemanticArena<'ast, 's>,
    /// Proxy binding index -> target outer binding for `global`/`nonlocal` writes.
    directive_targets: &'a FxHashMap<BindingIdx, BindingId>,
    /// Reusable per-file scratch buffers.
    scratch: FinalizeScratch<'sc>,
    /// Reusable output tables owned by `PySemantic`.
    out: FinalizeOut<'out>,
}

impl Finalizer<'_, '_, '_, '_, '_> {
    /// Look up one finalized symbol summary immutably by `sym`.
    #[inline]
    fn symbol_slot(&self, sym: SymbolIdx) -> SymbolSlot<'_> {
        let Ok(pos) = usize::try_from(sym.0) else {
            return SymbolSlot::Missing;
        };
        match self.out.symbols.get(pos) {
            Some(entry) => SymbolSlot::Found(entry),
            None => SymbolSlot::Missing,
        }
    }

    /// Look up one finalized symbol summary mutably by `sym`.
    #[inline]
    fn symbol_slot_mut(&mut self, sym: SymbolIdx) -> SymbolSlotMut<'_> {
        let Ok(pos) = usize::try_from(sym.0) else {
            return SymbolSlotMut::Missing;
        };
        match self.out.symbols.get_mut(pos) {
            Some(entry) => SymbolSlotMut::Found(entry),
            None => SymbolSlotMut::Missing,
        }
    }

    /// Populate per-binding site read counts, node anchors, and propagate sibling-branch aliases.
    fn init_site_reads(&mut self, branch_aliases: &[BranchAlias]) -> Result<(), ArenaHandleError> {
        let binding_count = self.arena.bindings.len();
        self.out.site_reads.clear();
        if self.out.site_reads.capacity() > binding_count.max(2048_usize) {
            self.out.site_reads.shrink_to(binding_count.max(2048_usize));
        }
        self.out.site_reads.reserve(binding_count);
        self.out.site_value_reads.clear();
        if self.out.site_value_reads.capacity() > binding_count.max(2048_usize) {
            self.out
                .site_value_reads
                .shrink_to(binding_count.max(2048_usize));
        }
        self.out.site_value_reads.reserve(binding_count);
        self.out.binding_nodes.clear();
        if self.out.binding_nodes.capacity() > binding_count.max(2048_usize) {
            self.out
                .binding_nodes
                .shrink_to(binding_count.max(2048_usize));
        }
        self.out.binding_nodes.reserve(binding_count);
        for binding in self.arena.bindings.iter() {
            self.out.site_reads.push(binding.all_reads);
            self.out.site_value_reads.push(binding.value_reads);
            self.out.binding_nodes.push(binding.decl_node);
        }
        for &BranchAlias { older, newer } in branch_aliases.iter().rev() {
            let add_all = self
                .out
                .site_reads
                .get(newer.index())
                .ok_or(ArenaHandleError::InvalidBinding(newer))?
                .0;
            let older_all = self
                .out
                .site_reads
                .get_mut(older.index())
                .ok_or(ArenaHandleError::InvalidBinding(older))?;
            older_all.0 = older_all.0.saturating_add(add_all);
            let add_val = self
                .out
                .site_value_reads
                .get(newer.index())
                .ok_or(ArenaHandleError::InvalidBinding(newer))?
                .0;
            let older_val = self
                .out
                .site_value_reads
                .get_mut(older.index())
                .ok_or(ArenaHandleError::InvalidBinding(older))?;
            older_val.0 = older_val.0.saturating_add(add_val);
        }
        Ok(())
    }

    /// Classify `self.scratch.chain` into declaration bindings, local deletion bindings, and deletion status.
    fn classify_binding_chain(&mut self, sid: ScopeId) -> Result<DeletionStatus, ArenaHandleError> {
        self.scratch.decl_bids.clear();
        if self.scratch.decl_bids.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.scratch.decl_bids.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.scratch.deletion_bid.clear();
        if self.scratch.deletion_bid.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.scratch.deletion_bid.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        let mut status = DeletionStatus::Undeleted;
        for &bid in self.scratch.chain.iter() {
            let binding = self.arena.binding(bid)?;
            if semantic_types::is_decl_binding(binding.kind) == Flag::Raised
                && binding.is_global() == Flag::Lowered
                && binding.is_nonlocal() == Flag::Lowered
            {
                self.scratch.decl_bids.push(bid);
            } else if matches!(binding.kind, ArenaBindingKind::Deletion) {
                status = DeletionStatus::Deleted;
                if !sid.is_global() {
                    self.scratch.deletion_bid.push(bid);
                }
            } else {
                // Proxy bindings are resolved in the proxy pass.
            }
        }
        Ok(status)
    }

    /// Finalize one non-empty declaration binding chain from `self.scratch.decl_bids` into a `SymbolSummary`.
    fn push_decl_symbol(
        &mut self,
        scope_id: ScopeIdx,
        scope_kind: ArenaScopeKind,
        deletion_status: DeletionStatus,
    ) -> Result<(), ArenaHandleError> {
        let Some(&first_bid) = self.scratch.decl_bids.first() else {
            return Ok(());
        };
        let first = self.arena.binding(first_bid)?;
        let Ok(raw_sym) = u32::try_from(self.out.symbols.len()) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let Ok(raw_add_start) = u32::try_from(self.out.additional_decls.len()) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let sym_idx = SymbolIdx(raw_sym);
        let mut total_reads = 0_u32;
        let mut total_value_reads = 0_u32;
        let mut total_writes = 0_u32;
        for (pos, &bid) in self.scratch.decl_bids.iter().enumerate() {
            let binding = self.arena.binding(bid)?;
            let reads = self
                .out
                .site_reads
                .get(bid.index())
                .ok_or(ArenaHandleError::InvalidBinding(bid))?
                .0;
            let val_reads = self
                .out
                .site_value_reads
                .get(bid.index())
                .ok_or(ArenaHandleError::InvalidBinding(bid))?
                .0;
            total_reads = total_reads.saturating_add(reads);
            total_value_reads = total_value_reads.saturating_add(val_reads);
            if pos > 0 {
                self.out
                    .additional_decls
                    .push(semantic_types::span_of(binding.range));
                total_writes = total_writes.saturating_add(1);
            }
            total_writes = total_writes.saturating_add(binding.extra_writes.0);
            let slot = self
                .scratch
                .targets
                .get_mut(bid.index())
                .ok_or(ArenaHandleError::InvalidBinding(bid))?;
            *slot = BindingTarget::Symbol(sym_idx);
        }
        let Ok(raw_add_end) = u32::try_from(self.out.additional_decls.len()) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let add_len = raw_add_end.saturating_sub(raw_add_start);
        let undeleted = match deletion_status {
            DeletionStatus::Deleted => Flag::Lowered,
            DeletionStatus::Undeleted => Flag::Raised,
        };
        self.out.symbols.push(SymbolSummary {
            primary: semantic_types::span_of(first.range),
            primary_node: first.decl_node,
            shadowed_node: SemanticAnchor::Absent,
            additional_start: DeclOffset(raw_add_start),
            additional_len: DeclCount(add_len),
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
        &mut self,
        del_bid: BindingId,
        scope_id: ScopeIdx,
    ) -> Result<(), ArenaHandleError> {
        let Ok(raw_sym) = u32::try_from(self.out.symbols.len()) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let sym_idx = SymbolIdx(raw_sym);
        let del = self.arena.binding(del_bid)?;
        let slot = self
            .scratch
            .targets
            .get_mut(del_bid.index())
            .ok_or(ArenaHandleError::InvalidBinding(del_bid))?;
        *slot = BindingTarget::Symbol(sym_idx);
        self.out.symbols.push(SymbolSummary {
            primary: semantic_types::span_of(del.range),
            primary_node: del.decl_node,
            shadowed_node: SemanticAnchor::Absent,
            additional_start: DeclOffset(0),
            additional_len: DeclCount(0),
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

    /// Aggregate all binding chains owned by one lexical scope `sid` into `out` and `scratch.targets`.
    fn build_scope_symbols(
        &mut self,
        scope_idx: ScopeIdx,
        sid: ScopeId,
    ) -> Result<(), ArenaHandleError> {
        let arena = self.arena;
        let scope_kind = arena.scope_kind(sid)?;
        for entry in arena.scope_bindings(sid) {
            debug_assert!(
                !entry.name.0.is_empty(),
                "bound identifier must be non-empty"
            );
            self.scratch.chain.clear();
            if self.scratch.chain.capacity() > SEMANTIC_AUX_SOFT_CAP {
                self.scratch.chain.shrink_to(SEMANTIC_AUX_SOFT_CAP);
            }
            self.scratch
                .chain
                .extend(arena.shadowed_bindings(entry.head));
            self.scratch.chain.reverse();
            let deletion_status = self.classify_binding_chain(sid)?;
            if self.scratch.decl_bids.is_empty() {
                if let Some(&del_bid) = self.scratch.deletion_bid.first() {
                    self.push_deletion_symbol(del_bid, scope_idx)?;
                }
                continue;
            }
            self.push_decl_symbol(scope_idx, scope_kind, deletion_status)?;
        }
        Ok(())
    }

    /// Populate `shadowed_node` on all symbols declared directly inside one scope `sid`.
    fn populate_scope_shadowed_nodes(&mut self, sid: ScopeId) -> Result<(), ArenaHandleError> {
        let arena = self.arena;
        for entry in arena.scope_bindings(sid) {
            let SymbolHit::Found(sym_idx) =
                first_symbol_in_chain(arena, entry.head, self.scratch.targets)?
            else {
                continue;
            };
            if let OptBinding::Some(outer_bid) =
                semantic_arena_resolve::find_shadowed_enclosing(arena, sid, entry.name)?
            {
                let outer_target = self
                    .scratch
                    .targets
                    .get(outer_bid.index())
                    .copied()
                    .ok_or(ArenaHandleError::InvalidBinding(outer_bid))?;
                if let BindingTarget::Symbol(outer_sym) = outer_target
                    && outer_sym != sym_idx
                {
                    let outer_anchor = match self.symbol_slot(outer_sym) {
                        SymbolSlot::Found(outer_entry) => outer_entry.primary_node,
                        SymbolSlot::Missing => SemanticAnchor::Absent,
                    };
                    if let SemanticAnchor::Found(outer_node) = outer_anchor
                        && let SymbolSlotMut::Found(inner_sym) = self.symbol_slot_mut(sym_idx)
                    {
                        inner_sym.shadowed_node = SemanticAnchor::Found(outer_node);
                    }
                }
            }
        }
        Ok(())
    }

    /// Mark direct non-symbol bindings (external globals, implicit cells, deletions, exception unbinds)
    /// before resolving `global`/`nonlocal` proxies so proxy targets are order-independent.
    fn mark_direct_non_symbol_targets(&mut self) {
        let arena = self.arena;
        for (idx, binding) in arena.bindings.iter().enumerate() {
            let Some(slot) = self.scratch.targets.get_mut(idx) else {
                continue;
            };
            if !matches!(*slot, BindingTarget::Unresolved) {
                continue;
            }
            match binding.kind {
                ArenaBindingKind::Global(OptBinding::None) => {
                    *slot = BindingTarget::ExternalGlobal;
                }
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
    fn resolve_proxies(&mut self) -> Result<(), ArenaHandleError> {
        let arena = self.arena;
        for (idx, binding) in arena.bindings.iter().enumerate() {
            if !matches!(
                self.scratch.targets.get(idx).copied(),
                Some(BindingTarget::Unresolved)
            ) {
                continue;
            }
            match binding.kind {
                ArenaBindingKind::Global(OptBinding::Some(target))
                | ArenaBindingKind::Nonlocal(target) => {
                    let resolved = self
                        .scratch
                        .targets
                        .get(target.index())
                        .copied()
                        .ok_or(ArenaHandleError::InvalidBinding(target))?;
                    if let Some(slot) = self.scratch.targets.get_mut(idx) {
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
                    let Ok(raw_idx) = u32::try_from(idx) else {
                        return Err(ArenaHandleError::CapacityOverflow);
                    };
                    let bidx = BindingIdx(raw_idx);
                    if let Some(&target) = self.directive_targets.get(&bidx) {
                        let target_slot = self
                            .scratch
                            .targets
                            .get(target.index())
                            .copied()
                            .ok_or(ArenaHandleError::InvalidBinding(target))?;
                        if let Some(slot) = self.scratch.targets.get_mut(idx) {
                            *slot = target_slot;
                        }
                        if let BindingTarget::Symbol(symbol) = target_slot {
                            let reads = match self.out.site_reads.get(idx) {
                                Some(count) => count.0,
                                None => 0_u32,
                            };
                            let val_reads = match self.out.site_value_reads.get(idx) {
                                Some(count) => count.0,
                                None => 0_u32,
                            };
                            if let SymbolSlotMut::Found(sym) = self.symbol_slot_mut(symbol) {
                                sym.writes.0 = sym.writes.0.saturating_add(1);
                                sym.reads.0 = sym.reads.0.saturating_add(reads);
                                sym.value_reads.0 = sym.value_reads.0.saturating_add(val_reads);
                            }
                        }
                    }
                }
            }
        }
        self.propagate_directive_extra_writes()
    }

    /// Propagate `AugAssign` extra writes on `global`/`nonlocal` proxies onto their target symbols.
    fn propagate_directive_extra_writes(&mut self) -> Result<(), ArenaHandleError> {
        for (idx, binding) in self.arena.bindings.iter().enumerate() {
            if binding.extra_writes.0 > 0 {
                let Ok(raw_idx) = u32::try_from(idx) else {
                    return Err(ArenaHandleError::CapacityOverflow);
                };
                let bidx = BindingIdx(raw_idx);
                if let Some(&target) = self.directive_targets.get(&bidx) {
                    let target_slot = self
                        .scratch
                        .targets
                        .get(target.index())
                        .copied()
                        .ok_or(ArenaHandleError::InvalidBinding(target))?;
                    if let BindingTarget::Symbol(symbol) = target_slot
                        && let SymbolSlotMut::Found(sym) = self.symbol_slot_mut(symbol)
                    {
                        sym.writes.0 = sym.writes.0.saturating_add(binding.extra_writes.0);
                    }
                }
            }
        }
        Ok(())
    }

    /// Pop any regions from `self.scratch.region_stack` that do not enclose `cur`.
    fn pop_closed_regions(&mut self, cur: ScopeRegion) {
        while let Some(&top_idx) = self.scratch.region_stack.last() {
            let keep = match usize::try_from(top_idx.0) {
                Ok(top_pos) => self
                    .out
                    .scope_regions
                    .get(top_pos)
                    .is_some_and(|top| top.origin == cur.origin && top.end >= cur.end),
                Err(_) => false,
            };
            if keep {
                break;
            }
            let popped = self.scratch.region_stack.pop();
            debug_assert!(popped.is_some(), "non-empty region stack popped");
        }
    }

    /// Sort `scope_regions` into preorder nesting order in O(S log S), then link each `parent` index in O(S).
    fn finalize_scope_regions(&mut self) {
        if self.out.scope_regions.is_empty() {
            return;
        }
        self.out.scope_regions.sort_unstable_by(|left, right| {
            left.origin
                .cmp(&right.origin)
                .then_with(|| left.start.cmp(&right.start))
                .then_with(|| right.end.cmp(&left.end))
                .then_with(|| left.seq.cmp(&right.seq))
        });
        self.scratch.region_stack.clear();
        if self.scratch.region_stack.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.scratch.region_stack.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        for idx in 0..self.out.scope_regions.len() {
            let Some(&cur) = self.out.scope_regions.get(idx) else {
                break;
            };
            self.pop_closed_regions(cur);
            let parent = match self.scratch.region_stack.last() {
                Some(&top) => top,
                None => NO_REGION_PARENT,
            };
            if let Some(slot) = self.out.scope_regions.get_mut(idx) {
                slot.parent = parent;
            }
            if let Ok(raw_idx) = u32::try_from(idx) {
                self.scratch.region_stack.push(RegionIdx(raw_idx));
            }
        }
    }
}

/// Populate reusable `PySemantic` tables in place from the completed `SemanticArena`.
pub(super) fn finalize_into(
    arena: &SemanticArena<'_, '_>,
    raw_occurrences: &[RecordedEntry],
    directive_targets: &FxHashMap<BindingIdx, BindingId>,
    branch_aliases: &[BranchAlias],
    qual_head_bloom: QualHeadBloom,
    target: FinalizeTarget<'_, '_>,
) -> Result<(), ArenaHandleError> {
    let FinalizeTarget { scratch, out } = target;
    semantic_arena_resolve::compute_scope_depths(arena, out.scope_depths)?;
    let mut finalizer = Finalizer {
        arena,
        directive_targets,
        scratch,
        out,
    };
    finalizer.finalize_scope_regions();
    finalizer.init_site_reads(branch_aliases)?;

    let binding_count = arena.bindings.len();
    finalizer.scratch.targets.clear();
    finalizer
        .scratch
        .targets
        .resize(binding_count, BindingTarget::Unresolved);
    finalizer.out.symbols.clear();
    finalizer.out.additional_decls.clear();
    for scope_idx in 0..arena.scopes.len() {
        let Ok(raw_sid) = u32::try_from(scope_idx) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        let sid = ScopeId::from_u32(raw_sid);
        finalizer.build_scope_symbols(ScopeIdx(raw_sid), sid)?;
    }
    for scope_idx in 1..arena.scopes.len() {
        let Ok(raw_sid) = u32::try_from(scope_idx) else {
            return Err(ArenaHandleError::CapacityOverflow);
        };
        finalizer.populate_scope_shadowed_nodes(ScopeId::from_u32(raw_sid))?;
    }
    finalizer.mark_direct_non_symbol_targets();
    finalizer.resolve_proxies()?;

    finalizer.out.occurrences_map.clear();
    finalizer.out.occurrences_map.reserve(raw_occurrences.len());
    for &RecordedEntry { target: key, occ } in raw_occurrences {
        let final_occ = resolve_recorded_occ(occ, arena, finalizer.scratch.targets)?;
        finalizer.out.occurrences_map.extend([(key, final_occ)]);
    }
    *finalizer.out.qual_head_bloom = qual_head_bloom;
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
                    symbol,
                    bid: BindingIdx(raw_bid),
                    qual_prefix,
                    res_kind: FinalResKind::Symbol,
                    access: rec.access,
                    use_site_reads: rec.use_site_reads,
                },
                BindingTarget::ExternalGlobal => FinalOcc {
                    symbol: SymbolIdx(0),
                    bid: NO_BINDING_IDX,
                    qual_prefix,
                    res_kind: FinalResKind::ExternalGlobal,
                    access: rec.access,
                    use_site_reads: Flag::Lowered,
                },
                BindingTarget::ImplicitBuiltin => FinalOcc {
                    symbol: SymbolIdx(0),
                    bid: NO_BINDING_IDX,
                    qual_prefix: QualPrefix::NONE,
                    res_kind: FinalResKind::Builtin,
                    access: rec.access,
                    use_site_reads: Flag::Lowered,
                },
                BindingTarget::DeletedUnbound => FinalOcc {
                    symbol: SymbolIdx(0),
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
            symbol: SymbolIdx(0),
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::BUILTIN,
            res_kind: FinalResKind::Builtin,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
        OccResolution::UnboundDeletedBuiltin => FinalOcc {
            symbol: SymbolIdx(0),
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::BUILTIN,
            res_kind: FinalResKind::Unbound,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
        OccResolution::ExternalGlobal => FinalOcc {
            symbol: SymbolIdx(0),
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::NONE,
            res_kind: FinalResKind::ExternalGlobal,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
        OccResolution::Unbound => FinalOcc {
            symbol: SymbolIdx(0),
            bid: NO_BINDING_IDX,
            qual_prefix: QualPrefix::NONE,
            res_kind: FinalResKind::Unbound,
            access: rec.access,
            use_site_reads: Flag::Lowered,
        },
    })
}
