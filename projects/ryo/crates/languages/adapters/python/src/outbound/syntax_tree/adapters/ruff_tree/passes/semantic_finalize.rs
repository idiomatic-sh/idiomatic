//! Finalization pass aggregating `ruff_python_semantic::SemanticModel` arenas into flat `PySemantic` tables.

use super::super::types::{AccessCount, DeclKind, IdentSlice, ScopeIdx, ScopedSpan, SymbolIdx};
use super::binding_target::{self, BindingStability, QualChain, SymbolLookup};
use super::semantic::{
    BindingTarget, FinalOcc, FinalResolution, LastOccCache, PySemantic, SiteRef, SymbolSummary,
};
use super::semantic_qual::{self, BindingQualTable};
use super::semantic_types::{
    self, BindingIdx, DriverOutput, OccResolution, OptBinding, PairedSiteReads, QualMatch,
    QualPrefix, RawCount, RecordedOcc, SemanticAnchor, SemanticTarget,
};
use compact_str::CompactString;
use core::cell::Cell;
use ruff_python_ast::NodeKind as RuffNodeKind;
use ruff_python_semantic::{BindingId, BindingKind, ScopeId, SemanticModel};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;

/// Aggregated symbol table and per-binding target map built from lexical scope chains.
struct BuiltSymbols {
    /// Mapping from `BindingId::index()` to its finalized symbol target.
    targets: Vec<BindingTarget>,
    /// Finalized per-symbol summaries.
    symbols: Vec<SymbolSummary>,
}

/// Borrowed raw tables passed into symbol-chain aggregation.
#[derive(Clone, Copy)]
struct SymbolBuildInputs<'a> {
    /// Total references (loads + deletions) per `BindingId::index()`.
    all_reads: &'a [RawCount],
    /// Value loads only per `BindingId::index()`.
    value_reads: &'a [RawCount],
    /// Extra write counts per `BindingId::index()`.
    extra_writes: &'a [RawCount],
    /// Dense `BindingId::index()` -> canonical AST node anchor.
    binding_nodes: &'a [SemanticAnchor],
}

/// Whether a lexical symbol chain includes any `del` binding in its owning scope.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeletionStatus {
    /// No `del` binding occurred in the symbol's chain.
    Undeleted,
    /// At least one `del` binding occurred in the symbol's chain.
    Deleted,
}

/// Reusable scratch vectors for aggregating binding chains across lexical scopes.
struct ChainScratch {
    /// Reversed shadowed-binding chain for one name in one scope.
    chain: Vec<BindingId>,
    /// Concrete declaration bindings in source order.
    decl_bids: Vec<BindingId>,
    /// Non-global deletion bindings in source order.
    deletion_bid: Vec<BindingId>,
}

/// Classify a binding chain into declaration bindings, local deletion bindings, and deletion status.
fn classify_binding_chain(
    semantic: &SemanticModel<'_>,
    sid: ScopeId,
    scratch: &mut ChainScratch,
) -> DeletionStatus {
    scratch.decl_bids.clear();
    scratch.deletion_bid.clear();
    let mut status = DeletionStatus::Undeleted;
    for &bid in &scratch.chain {
        let binding = semantic.binding(bid);
        if semantic_types::is_decl_binding(&binding.kind) == Flag::Raised
            && !binding.is_global()
            && !binding.is_nonlocal()
        {
            scratch.decl_bids.push(bid);
        } else if matches!(binding.kind, BindingKind::Deletion) {
            status = DeletionStatus::Deleted;
            if !sid.is_global() {
                scratch.deletion_bid.push(bid);
            }
        } else {
            // Non-declaration proxy or builtin bindings are resolved in the proxy pass.
        }
    }
    status
}

/// Aggregate all binding chains owned by one lexical scope `sid` into `built`.
fn build_scope_symbols(
    semantic: &SemanticModel<'_>,
    scope_idx: usize,
    sid: ScopeId,
    scope: &ruff_python_semantic::Scope<'_>,
    inputs: SymbolBuildInputs<'_>,
    scratch: &mut ChainScratch,
    built: &mut BuiltSymbols,
) {
    for (name, head_bid) in scope.bindings() {
        debug_assert!(!name.is_empty(), "bound identifier must be non-empty");
        scratch.chain.clear();
        scratch.chain.extend(scope.shadowed_bindings(head_bid));
        scratch.chain.reverse();
        let deletion_status = classify_binding_chain(semantic, sid, scratch);
        if scratch.decl_bids.is_empty() {
            if let Some(&del_bid) = scratch.deletion_bid.first() {
                push_deletion_symbol(
                    semantic,
                    del_bid,
                    ScopeIdx(scope_idx),
                    inputs.binding_nodes,
                    &mut built.targets,
                    &mut built.symbols,
                );
            }
            continue;
        }
        push_decl_symbol(
            semantic,
            &scratch.decl_bids,
            ScopeIdx(scope_idx),
            deletion_status,
            inputs,
            built,
        );
    }
}

/// Build per-symbol summaries and binding-to-symbol mappings from all lexical scope chains.
fn build_symbols(semantic: &SemanticModel<'_>, inputs: SymbolBuildInputs<'_>) -> BuiltSymbols {
    let mut built = BuiltSymbols {
        targets: vec![BindingTarget::None; semantic.bindings.len()],
        symbols: Vec::with_capacity(semantic.bindings.len()),
    };
    let mut scratch = ChainScratch {
        chain: Vec::new(),
        decl_bids: Vec::new(),
        deletion_bid: Vec::new(),
    };

    for scope_idx in 0..semantic.scopes.len() {
        let Ok(raw_sid) = u32::try_from(scope_idx) else {
            break;
        };
        let sid = ScopeId::from_u32(raw_sid);
        let Some(scope) = semantic.scopes.get(sid) else {
            continue;
        };
        build_scope_symbols(
            semantic,
            scope_idx,
            sid,
            scope,
            inputs,
            &mut scratch,
            &mut built,
        );
    }
    built
}

/// Finalize one non-empty declaration binding chain into a `SymbolSummary`.
fn push_decl_symbol(
    semantic: &SemanticModel<'_>,
    decl_bids: &[BindingId],
    scope_id: ScopeIdx,
    deletion_status: DeletionStatus,
    inputs: SymbolBuildInputs<'_>,
    built: &mut BuiltSymbols,
) {
    let Some(&first_bid) = decl_bids.first() else {
        return;
    };
    let Ok(raw_sid) = u32::try_from(scope_id.0) else {
        return;
    };
    let Some(scope) = semantic.scopes.get(ScopeId::from_u32(raw_sid)) else {
        return;
    };
    let first = semantic.binding(first_bid);
    let primary_node = inputs
        .binding_nodes
        .get(first_bid.index())
        .copied()
        .unwrap_or(SemanticAnchor::Absent);
    let sym_idx = SymbolIdx(built.symbols.len());
    let mut additional = Vec::new();
    let mut total_reads = 0_usize;
    let mut total_value_reads = 0_usize;
    let mut total_writes = 0_usize;
    for (pos, &bid) in decl_bids.iter().enumerate() {
        let binding = semantic.binding(bid);
        let reads = inputs.all_reads.get(bid.index()).map_or(0, |count| count.0);
        let val_reads = inputs
            .value_reads
            .get(bid.index())
            .map_or(0, |count| count.0);
        total_reads = total_reads.saturating_add(reads);
        total_value_reads = total_value_reads.saturating_add(val_reads);
        if pos > 0 {
            additional.push(semantic_types::span_of(binding.range));
            total_writes = total_writes.saturating_add(1);
        }
        let extra = inputs
            .extra_writes
            .get(bid.index())
            .map_or(0, |count| count.0);
        total_writes = total_writes.saturating_add(extra);
        if let Some(slot) = built.targets.get_mut(bid.index()) {
            *slot = BindingTarget::Symbol(sym_idx);
        }
    }
    let undeleted = match deletion_status {
        DeletionStatus::Deleted => Flag::Lowered,
        DeletionStatus::Undeleted => Flag::Raised,
    };
    built.symbols.push(SymbolSummary {
        primary: semantic_types::span_of(first.range),
        primary_node,
        shadowed_node: SemanticAnchor::Absent,
        additional,
        kind: semantic_types::map_decl_kind(first, scope.kind),
        scope_id,
        reads: AccessCount(i64::try_from(total_reads).unwrap_or(i64::MAX)),
        value_reads: AccessCount(i64::try_from(total_value_reads).unwrap_or(i64::MAX)),
        writes: AccessCount(i64::try_from(total_writes).unwrap_or(i64::MAX)),
        primary_bid: BindingIdx::from(first_bid),
        undeleted,
    });
}

/// Record a deletion-only local symbol placeholder when a scope deletes an unbound local name.
fn push_deletion_symbol(
    semantic: &SemanticModel<'_>,
    del_bid: BindingId,
    scope_id: ScopeIdx,
    binding_nodes: &[SemanticAnchor],
    targets: &mut [BindingTarget],
    symbols: &mut Vec<SymbolSummary>,
) {
    let sym_idx = SymbolIdx(symbols.len());
    let del = semantic.binding(del_bid);
    let primary_node = binding_nodes
        .get(del_bid.index())
        .copied()
        .unwrap_or(SemanticAnchor::Absent);
    if let Some(slot) = targets.get_mut(del_bid.index()) {
        *slot = BindingTarget::Symbol(sym_idx);
    }
    symbols.push(SymbolSummary {
        primary: semantic_types::span_of(del.range),
        primary_node,
        shadowed_node: SemanticAnchor::Absent,
        additional: Vec::new(),
        kind: DeclKind::Variable,
        scope_id,
        reads: AccessCount(0),
        value_reads: AccessCount(0),
        writes: AccessCount(0),
        primary_bid: BindingIdx::from(del_bid),
        undeleted: Flag::Lowered,
    });
}

/// Populate `shadowed_node` on all symbols declared directly inside one scope `sid`.
fn populate_scope_shadowed_nodes(
    semantic: &SemanticModel<'_>,
    sid: ScopeId,
    scope: &ruff_python_semantic::Scope<'_>,
    targets: &[BindingTarget],
    symbols: &mut [SymbolSummary],
) {
    for (name, head_bid) in scope.bindings() {
        let sym_opt = scope.shadowed_bindings(head_bid).find_map(|bid| {
            match targets
                .get(bid.index())
                .copied()
                .unwrap_or(BindingTarget::None)
            {
                BindingTarget::Symbol(sym_idx) => Some(sym_idx),
                BindingTarget::ExternalGlobal | BindingTarget::None => None,
            }
        });
        let Some(sym_idx) = sym_opt else {
            continue;
        };
        if let OptBinding::Some(outer_bid) =
            semantic_types::find_shadowed_enclosing(semantic, sid, IdentSlice(name))
            && let Some(BindingTarget::Symbol(outer_sym)) = targets.get(outer_bid.index()).copied()
            && outer_sym != sym_idx
            && let Some(SemanticAnchor::Found(outer_node)) =
                symbols.get(outer_sym.0).map(|sym| sym.primary_node)
            && let Some(inner_sym) = symbols.get_mut(sym_idx.0)
        {
            inner_sym.shadowed_node = SemanticAnchor::Found(outer_node);
        }
    }
}

/// Populate `shadowed_node` on inner lexical symbols that shadow an enclosing-scope declaration.
fn populate_shadowed_nodes(
    semantic: &SemanticModel<'_>,
    targets: &[BindingTarget],
    symbols: &mut [SymbolSummary],
) {
    for scope_idx in 1..semantic.scopes.len() {
        let Ok(raw_sid) = u32::try_from(scope_idx) else {
            break;
        };
        let sid = ScopeId::from_u32(raw_sid);
        let Some(scope) = semantic.scopes.get(sid) else {
            continue;
        };
        populate_scope_shadowed_nodes(semantic, sid, scope, targets, symbols);
    }
}

/// Populate `shadowed_node` on inner symbols and resolve `global`/`nonlocal` proxy bindings.
fn resolve_shadowed_and_proxies(
    semantic: &SemanticModel<'_>,
    site_reads_raw: &[RawCount],
    site_value_reads_raw: &[RawCount],
    extra_writes: &[RawCount],
    directive_targets: &FxHashMap<BindingIdx, BindingId>,
    targets: &mut [BindingTarget],
    symbols: &mut [SymbolSummary],
) {
    populate_shadowed_nodes(semantic, targets, symbols);

    for (idx, binding) in semantic.bindings.iter().enumerate() {
        if !matches!(targets.get(idx).copied(), Some(BindingTarget::None)) {
            continue;
        }
        match binding.kind {
            BindingKind::Global(Some(target)) | BindingKind::Nonlocal(target, _) => {
                let resolved = targets
                    .get(target.index())
                    .copied()
                    .unwrap_or(BindingTarget::None);
                if let Some(slot) = targets.get_mut(idx) {
                    *slot = resolved;
                }
            }
            BindingKind::Global(None) => {
                if let Some(slot) = targets.get_mut(idx) {
                    *slot = BindingTarget::ExternalGlobal;
                }
            }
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
            | BindingKind::BoundException
            | BindingKind::Builtin
            | BindingKind::Deletion
            | BindingKind::UnboundException(_)
            | BindingKind::DunderClassCell => {
                if let Some(&target) = directive_targets.get(&BindingIdx(idx)) {
                    let target_slot = targets
                        .get(target.index())
                        .copied()
                        .unwrap_or(BindingTarget::None);
                    if let Some(slot) = targets.get_mut(idx) {
                        *slot = target_slot;
                    }
                    if let BindingTarget::Symbol(symbol) = target_slot
                        && let Some(sym) = symbols.get_mut(symbol.0)
                    {
                        sym.writes.0 = sym.writes.0.saturating_add(1);
                        let reads = site_reads_raw.get(idx).map_or(0, |count| count.0);
                        let val_reads = site_value_reads_raw.get(idx).map_or(0, |count| count.0);
                        sym.reads.0 = sym
                            .reads
                            .0
                            .saturating_add(i64::try_from(reads).unwrap_or(0));
                        sym.value_reads.0 = sym
                            .value_reads
                            .0
                            .saturating_add(i64::try_from(val_reads).unwrap_or(0));
                    }
                }
            }
        }
    }

    for (idx, extra) in extra_writes.iter().enumerate() {
        if extra.0 > 0
            && let Some(&target) = directive_targets.get(&BindingIdx(idx))
            && let Some(BindingTarget::Symbol(symbol)) = targets.get(target.index()).copied()
            && let Some(sym) = symbols.get_mut(symbol.0)
        {
            sym.writes.0 = sym
                .writes
                .0
                .saturating_add(i64::try_from(extra.0).unwrap_or(0));
        }
    }
}

/// Aggregate raw `SemanticModel` arenas into flat O(1) `PySemantic` lookup tables.
pub(super) fn finalize(output: DriverOutput<'_>) -> PySemantic {
    let scope_depths = semantic_types::compute_scope_depths(&output.semantic);
    let PairedSiteReads {
        all_reads: site_reads_raw,
        value_reads: site_value_reads_raw,
    } = semantic_types::compute_paired_site_reads(
        &output.semantic,
        &output.suppressed_reads,
        &output.extra_reads,
        &output.branch_aliases,
    );
    let build_inputs = SymbolBuildInputs {
        all_reads: &site_reads_raw,
        value_reads: &site_value_reads_raw,
        extra_writes: &output.extra_writes,
        binding_nodes: &output.binding_nodes,
    };
    let BuiltSymbols {
        mut targets,
        mut symbols,
    } = build_symbols(&output.semantic, build_inputs);
    resolve_shadowed_and_proxies(
        &output.semantic,
        &site_reads_raw,
        &site_value_reads_raw,
        &output.extra_writes,
        &output.directive_targets,
        &mut targets,
        &mut symbols,
    );

    let BindingQualTable {
        by_binding: binding_qual,
        prefixes: import_prefixes,
    } = semantic_qual::build_binding_qual_table(&output.semantic);

    let mut occurrences =
        FxHashMap::with_capacity_and_hasher(output.occurrences.len(), FxBuildHasher);
    for (key, rec) in output.occurrences {
        let final_occ = resolve_recorded_occ(
            rec,
            &output.semantic,
            &targets,
            &output.binding_nodes,
            &binding_qual,
        );
        occurrences.extend([(key, final_occ)]);
    }
    let binding_targets = build_binding_targets(
        &symbols,
        &occurrences,
        &import_prefixes,
        &output.binding_inits,
    );
    PySemantic {
        scope_depths,
        symbols,
        binding_targets,
        site_reads: site_reads_raw
            .into_iter()
            .map(|count| AccessCount(i64::try_from(count.0).unwrap_or(i64::MAX)))
            .collect(),
        site_value_reads: site_value_reads_raw
            .into_iter()
            .map(|count| AccessCount(i64::try_from(count.0).unwrap_or(i64::MAX)))
            .collect(),
        occurrences,
        node_scopes: output.node_scopes,
        import_prefixes,
        qual_head_bloom: output.qual_head_bloom,
        last_occ: Cell::new(LastOccCache::Empty),
    }
}

/// Resolve stable initializer targets for finalized symbols.
fn build_binding_targets(
    symbols: &[SymbolSummary],
    occurrences: &FxHashMap<SemanticTarget, FinalOcc>,
    import_prefixes: &[super::super::types::QualifiedText],
    binding_inits: &FxHashMap<BindingIdx, binding_target::BindingInit>,
) -> Vec<binding_target::ResolvedBindingTarget> {
    let primary_bids: Vec<BindingIdx> = symbols.iter().map(|sym| sym.primary_bid).collect();
    let stability: Vec<BindingStability> = symbols
        .iter()
        .map(|sym| {
            if sym.additional.is_empty() && sym.writes.0 == 0 && sym.undeleted == Flag::Raised {
                BindingStability::Stable
            } else {
                BindingStability::Unstable
            }
        })
        .collect();
    let resolve_qual = |chain: &QualChain| -> QualMatch {
        let head_key = SemanticTarget {
            span: chain.head,
            kind: RuffNodeKind::ExprName,
        };
        let Some(&occ) = occurrences.get(&head_key) else {
            return QualMatch::Absent;
        };
        if occ.qual_prefix == QualPrefix::None {
            return QualMatch::Absent;
        }
        let attr_refs: Vec<&str> = chain.attrs.iter().map(CompactString::as_str).collect();
        semantic_qual::format_chain_with_prefix(
            occ.qual_prefix,
            chain.head_name.as_str(),
            &attr_refs,
            import_prefixes,
        )
    };
    let occ_symbol = |span: ScopedSpan| -> SymbolLookup {
        let key = SemanticTarget {
            span,
            kind: RuffNodeKind::ExprName,
        };
        match occurrences.get(&key).map(|occ| occ.resolution) {
            Some(FinalResolution::Symbol(sym_idx)) => SymbolLookup::Found(sym_idx),
            _ => SymbolLookup::Absent,
        }
    };
    binding_target::finalize_targets(
        &primary_bids,
        &stability,
        binding_inits,
        &resolve_qual,
        &occ_symbol,
    )
}

/// Convert one raw `RecordedOcc` into a finalized `FinalOcc`.
fn resolve_recorded_occ(
    rec: RecordedOcc,
    semantic: &SemanticModel<'_>,
    targets: &[BindingTarget],
    binding_nodes: &[SemanticAnchor],
    binding_qual: &[QualPrefix],
) -> FinalOcc {
    match rec.resolution {
        OccResolution::Binding(bid) | OccResolution::DeletedGlobalBuiltin(bid) => {
            let deleted_builtin = matches!(rec.resolution, OccResolution::DeletedGlobalBuiltin(_));
            if semantic.binding(bid).kind.is_builtin() {
                return FinalOcc {
                    resolution: FinalResolution::Builtin,
                    site: SiteRef::None,
                    decl_node: SemanticAnchor::Absent,
                    access: rec.access,
                    qual_prefix: QualPrefix::Builtin,
                };
            }
            let site = if rec.use_site_reads == Flag::Raised {
                SiteRef::Binding(BindingIdx::from(bid))
            } else {
                SiteRef::None
            };
            let decl_node = binding_nodes
                .get(bid.index())
                .copied()
                .unwrap_or(SemanticAnchor::Absent);
            let qual_prefix = if deleted_builtin {
                QualPrefix::Builtin
            } else if rec.qual_eligible == Flag::Lowered {
                QualPrefix::None
            } else {
                binding_qual
                    .get(bid.index())
                    .copied()
                    .unwrap_or(QualPrefix::None)
            };
            let (resolution, final_site, final_decl) = match targets
                .get(bid.index())
                .copied()
                .unwrap_or(BindingTarget::None)
            {
                BindingTarget::Symbol(symbol) => (FinalResolution::Symbol(symbol), site, decl_node),
                BindingTarget::ExternalGlobal => (
                    FinalResolution::ExternalGlobal,
                    SiteRef::None,
                    SemanticAnchor::Absent,
                ),
                BindingTarget::None => (
                    FinalResolution::Unbound,
                    SiteRef::None,
                    SemanticAnchor::Absent,
                ),
            };
            FinalOcc {
                resolution,
                site: final_site,
                decl_node: final_decl,
                access: rec.access,
                qual_prefix,
            }
        }
        OccResolution::Builtin => FinalOcc {
            resolution: FinalResolution::Builtin,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
            qual_prefix: QualPrefix::Builtin,
        },
        OccResolution::UnboundDeletedBuiltin => FinalOcc {
            resolution: FinalResolution::Unbound,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
            qual_prefix: QualPrefix::Builtin,
        },
        OccResolution::ExternalGlobal => FinalOcc {
            resolution: FinalResolution::ExternalGlobal,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
            qual_prefix: QualPrefix::None,
        },
        OccResolution::Unbound => FinalOcc {
            resolution: FinalResolution::Unbound,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
            qual_prefix: QualPrefix::None,
        },
    }
}
