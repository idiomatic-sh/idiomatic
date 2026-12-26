//! Unified Python semantic analysis pass over `ruff_python_semantic::SemanticModel`.
//!
//! Replaces hand-rolled LEGB scope, binding, and qualified-name passes with Astral's
//! `ruff_python_semantic` arena model and `ruff_python_stdlib` builtin tables.

use super::super::constants::{ADDITIONAL_DECL, KIND_GLOBAL, PRIMARY_DECL};
use super::super::types::{
    AccessCount, AnnotationOrigin, DeclKind, IdentSlice, QualifiedText, ScopeDepth, ScopeIdx,
    ScopedSpan, SourceMode, StringAnnotations, SymbolIdx,
};
use super::binding_target::{self, ResolvedBindingTarget};
use super::semantic_types::{
    self, BindingIdx, DriverOutput, OccResolution, OptBinding, RawCount, ReadCountMode,
    RecordedOcc, SemanticAnchor,
};
use super::semantic_visit;
use ruff_python_ast::{Mod, PythonVersion};
use ruff_python_semantic::{BindingId, BindingKind, ScopeId, SemanticModel};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{ByteSpan, Flag, SyntaxProperty};

/// Indexed per-symbol summary aggregated from a `SemanticModel` scope binding chain.
struct SymbolSummary {
    /// Earliest declaration span in the owning lexical scope (`start` is `BindingId`).
    primary: ByteSpan,
    /// Exact AST span of the primary declaration production (e.g. `ClassDef`, `FunctionDef`, `Alias`, `Name`, `Arg`).
    primary_node: ScopedSpan,
    /// Nearest enclosing-scope binding's AST node span shadowed by this symbol, if any.
    shadowed_node: SemanticAnchor,
    /// Subsequent declaration spans for the same `(scope, name)` chain.
    additional: Vec<ByteSpan>,
    /// Canonical declaration kind from the primary binding.
    kind: DeclKind,
    /// Owning lexical scope ordinal.
    scope_id: ScopeIdx,
    /// Total resolved reads across every binding site of this symbol.
    reads: AccessCount,
    /// Total resolved runtime value loads (excluding `del` targets) across this symbol.
    value_reads: AccessCount,
    /// Total write/rebind occurrences after the primary declaration.
    writes: AccessCount,
    /// Primary declaration `BindingIdx` for initializer-target resolution.
    primary_bid: BindingIdx,
    /// Raised when this symbol is never deleted in its owning scope.
    undeleted: Flag,
}

/// Mapping from a `ruff_python_semantic::BindingId` to its finalized `SymbolSummary`.
#[derive(Clone, Copy)]
enum BindingTarget {
    /// Binding does not correspond to a user lexical symbol (e.g. builtin or deletion).
    None,
    /// Resolved to lexical symbol `SymbolIdx`.
    Symbol(SymbolIdx),
    /// Explicit `global name` with no static module declaration.
    ExternalGlobal,
}

/// Finalized occurrence record stored per `ScopedSpan`.
#[derive(Clone, Copy)]
struct FinalOcc {
    /// Resolution outcome at this AST node.
    resolution: FinalResolution,
    /// Specific binding site index when this occurrence is a declaration/write.
    site: SiteRef,
    /// Exact reaching binding AST node resolved by `ruff_python_semantic`, if available.
    decl_node: SemanticAnchor,
    /// Access mode at this occurrence.
    access: BindingAccess,
}

/// Whether a finalized occurrence points to a concrete `BindingId` site.
#[derive(Clone, Copy)]
enum SiteRef {
    /// Read or unresolved occurrence (reports symbol-level read count).
    None,
    /// Declaration/write occurrence (reports site-specific read count).
    Binding(BindingIdx),
}

/// Finalized resolution outcome for one binding occurrence.
#[derive(Clone, Copy)]
enum FinalResolution {
    /// Resolved to concrete lexical symbol `SymbolIdx`.
    Symbol(SymbolIdx),
    /// Resolved to a Python builtin.
    Builtin,
    /// Resolved to an explicit `global` name without a static module binding.
    ExternalGlobal,
    /// Unbound name.
    Unbound,
}

/// Lazily built per-file Python semantic tables backed by `ruff_python_semantic::SemanticModel`.
pub(in super::super) struct PySemantic {
    /// Lexical nesting depth indexed by `ScopeId::index()`.
    scope_depths: Vec<ScopeDepth>,
    /// Finalized per-symbol summaries.
    symbols: Vec<SymbolSummary>,
    /// Finalized stable targets indexed by `SymbolIdx::0`.
    binding_targets: Vec<ResolvedBindingTarget>,
    /// Per-`BindingId` finalized site read counts (loads + deletes).
    site_reads: Vec<AccessCount>,
    /// Per-`BindingId` finalized site value-read counts (loads only).
    site_value_reads: Vec<AccessCount>,
    /// Finalized binding occurrences keyed by `ScopedSpan`.
    occurrences: FxHashMap<ScopedSpan, FinalOcc>,
    /// Owning lexical scope ordinal keyed by `ScopedSpan`.
    node_scopes: FxHashMap<ScopedSpan, ScopeIdx>,
    /// Resolved dotted qualified names keyed by `ScopedSpan`.
    qualified: FxHashMap<ScopedSpan, QualifiedText>,
}

impl PySemantic {
    /// Build unified semantic, binding, scope, and qualified-name tables for one Python module.
    pub(in super::super) fn build(
        module: &Mod,
        source_mode: SourceMode,
        target_version: PythonVersion,
        annotations: &StringAnnotations,
    ) -> Self {
        let output = semantic_visit::run(module, source_mode, target_version, annotations);
        finalize(output)
    }

    /// Answer `SyntaxProperty::QualifiedName` for `key`.
    pub(in super::super) fn qualified_name(&self, key: ScopedSpan) -> SyntaxValue {
        self.qualified
            .get(&key)
            .map_or(SyntaxValue::Absent, |name| {
                SyntaxValue::Text(name.0.as_ref().into())
            })
    }

    /// Resolve a pure O(1) semantic edge (`Declaration` or `Shadowed`) to its target `ScopedSpan`.
    pub(in super::super) fn semantic_anchor(
        &self,
        key: ScopedSpan,
        edge: SemanticEdge,
    ) -> SemanticAnchor {
        let Some(&occ) = self.occurrences.get(&key) else {
            return SemanticAnchor::Absent;
        };
        let FinalResolution::Symbol(sym_idx) = occ.resolution else {
            return SemanticAnchor::Absent;
        };
        let Some(sym) = self.symbols.get(sym_idx.0) else {
            return SemanticAnchor::Absent;
        };
        match edge {
            SemanticEdge::Declaration => match occ.decl_node {
                SemanticAnchor::Found(node) => SemanticAnchor::Found(node),
                SemanticAnchor::Absent => SemanticAnchor::Found(sym.primary_node),
            },
            SemanticEdge::Shadowed => sym.shadowed_node,
        }
    }

    /// Answer a `Binding*` or `ScopeId` property for `key`.
    pub(in super::super) fn query(&self, key: ScopedSpan, property: SyntaxProperty) -> SyntaxValue {
        if property == SyntaxProperty::ScopeId {
            return match self.node_scopes.get(&key) {
                Some(&sid) => i64::try_from(sid.0).map_or(SyntaxValue::Absent, |num| {
                    SyntaxValue::Number(num.into())
                }),
                None => SyntaxValue::Absent,
            };
        }
        let Some(&occ) = self.occurrences.get(&key) else {
            return SyntaxValue::Absent;
        };
        if property == SyntaxProperty::BindingAccess {
            return SyntaxValue::BindingAccess(occ.access);
        }
        let sym_idx = match occ.resolution {
            FinalResolution::Symbol(idx) => idx,
            FinalResolution::Builtin => {
                return if property == SyntaxProperty::BindingState {
                    SyntaxValue::BindingState(BindingState::Builtin)
                } else {
                    SyntaxValue::Absent
                };
            }
            FinalResolution::ExternalGlobal => return query_external_global(property),
            FinalResolution::Unbound => {
                return if property == SyntaxProperty::BindingState {
                    SyntaxValue::BindingState(BindingState::Unbound)
                } else {
                    SyntaxValue::Absent
                };
            }
        };
        let Some(sym) = self.symbols.get(sym_idx.0) else {
            return SyntaxValue::Absent;
        };
        self.query_symbol_property(sym_idx, sym, occ, property)
    }

    /// Answer a `Binding*` property for a resolved lexical `SymbolSummary`.
    fn query_symbol_property(
        &self,
        sym_idx: SymbolIdx,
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
            return SyntaxValue::BindingState(if sym.additional.is_empty() {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            });
        }
        if property == SyntaxProperty::BindingReads {
            let count = match occ.site {
                SiteRef::Binding(idx) => match self.site_reads.get(idx.0) {
                    Some(&site_count) => site_count,
                    None => return SyntaxValue::Absent,
                },
                SiteRef::None => sym.reads,
            };
            return SyntaxValue::Number(count.0.into());
        }
        if property == SyntaxProperty::BindingValueReads {
            let count = match occ.site {
                SiteRef::Binding(idx) => match self.site_value_reads.get(idx.0) {
                    Some(&site_count) => site_count,
                    None => return SyntaxValue::Absent,
                },
                SiteRef::None => sym.value_reads,
            };
            return SyntaxValue::Number(count.0.into());
        }
        if property == SyntaxProperty::BindingTarget {
            return self
                .binding_targets
                .get(sym_idx.0)
                .map_or(SyntaxValue::Absent, binding_target::to_syntax_value);
        }
        if property == SyntaxProperty::BindingWrites {
            return SyntaxValue::Number(sym.writes.0.into());
        }
        if property == SyntaxProperty::BindingDepth {
            return self
                .scope_depths
                .get(sym.scope_id.0)
                .map_or(SyntaxValue::Absent, |depth| {
                    SyntaxValue::Number(depth.0.into())
                });
        }
        if property == SyntaxProperty::BindingDeclaration {
            let mut items = Vec::with_capacity(1 + sym.additional.len());
            items.push(SyntaxItem {
                span: sym.primary,
                key: SyntaxItemKey::Text(PRIMARY_DECL.into()),
            });
            for &extra in &sym.additional {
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
    /// Binding index -> canonical AST node `ScopedSpan`.
    binding_nodes: &'a FxHashMap<BindingIdx, ScopedSpan>,
}

/// Build per-symbol summaries and binding-to-symbol mappings from all lexical scope chains.
fn build_symbols(semantic: &SemanticModel<'_>, inputs: SymbolBuildInputs<'_>) -> BuiltSymbols {
    let mut built = BuiltSymbols {
        targets: vec![BindingTarget::None; semantic.bindings.len()],
        symbols: Vec::new(),
    };
    let mut chain: Vec<BindingId> = Vec::new();

    for scope_idx in 0..semantic.scopes.len() {
        let sid = ScopeId::from_u32(u32::try_from(scope_idx).unwrap_or(0));
        let Some(scope) = semantic.scopes.get(sid) else {
            continue;
        };
        for (name, head_bid) in scope.bindings() {
            debug_assert!(!name.is_empty(), "bound identifier must be non-empty");
            chain.clear();
            chain.extend(scope.shadowed_bindings(head_bid));
            chain.reverse();
            let mut decl_bids: Vec<BindingId> = Vec::new();
            let mut deletion_bid: Vec<BindingId> = Vec::new();
            let mut has_deletion = Flag::Lowered;
            for &bid in &chain {
                let binding = semantic.binding(bid);
                if semantic_types::is_decl_binding(&binding.kind) == Flag::Raised
                    && !binding.is_global()
                    && !binding.is_nonlocal()
                {
                    decl_bids.push(bid);
                } else if matches!(binding.kind, BindingKind::Deletion) {
                    has_deletion = Flag::Raised;
                    if !sid.is_global() {
                        deletion_bid.push(bid);
                    }
                } else {
                    // Non-declaration proxy or builtin bindings are resolved in the proxy pass.
                }
            }
            if decl_bids.is_empty() {
                if let Some(&del_bid) = deletion_bid.first() {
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
                &decl_bids,
                ScopeIdx(scope_idx),
                has_deletion,
                inputs,
                &mut built,
            );
        }
    }
    built
}

/// Finalize one non-empty declaration binding chain into a `SymbolSummary`.
fn push_decl_symbol(
    semantic: &SemanticModel<'_>,
    decl_bids: &[BindingId],
    scope_id: ScopeIdx,
    has_deletion: Flag,
    inputs: SymbolBuildInputs<'_>,
    built: &mut BuiltSymbols,
) {
    let Some(&first_bid) = decl_bids.first() else {
        return;
    };
    let Some(scope) = semantic
        .scopes
        .get(ScopeId::from_u32(u32::try_from(scope_id.0).unwrap_or(0)))
    else {
        return;
    };
    let first = semantic.binding(first_bid);
    let primary_node = inputs
        .binding_nodes
        .get(&BindingIdx::from(first_bid))
        .copied()
        .unwrap_or_else(|| semantic_types::scoped_span(AnnotationOrigin::Main, first.range));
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
    let is_alias = if first.is_deferred_type_alias() {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let undeleted = if has_deletion == Flag::Raised {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    built.symbols.push(SymbolSummary {
        primary: semantic_types::span_of(first.range),
        primary_node,
        shadowed_node: SemanticAnchor::Absent,
        additional,
        kind: semantic_types::map_decl_kind(&first.kind, is_alias, scope.kind),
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
    binding_nodes: &FxHashMap<BindingIdx, ScopedSpan>,
    targets: &mut [BindingTarget],
    symbols: &mut Vec<SymbolSummary>,
) {
    let sym_idx = SymbolIdx(symbols.len());
    let del = semantic.binding(del_bid);
    let primary_node = binding_nodes
        .get(&BindingIdx::from(del_bid))
        .copied()
        .unwrap_or_else(|| semantic_types::scoped_span(AnnotationOrigin::Main, del.range));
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

/// Populate `shadowed_node` on inner lexical symbols that shadow an enclosing-scope declaration.
fn populate_shadowed_nodes(
    semantic: &SemanticModel<'_>,
    targets: &[BindingTarget],
    symbols: &mut [SymbolSummary],
) {
    for scope_idx in 1..semantic.scopes.len() {
        let sid = ScopeId::from_u32(u32::try_from(scope_idx).unwrap_or(0));
        let Some(scope) = semantic.scopes.get(sid) else {
            continue;
        };
        for (name, head_bid) in scope.bindings() {
            let sym_opt = scope.shadowed_bindings(head_bid).find_map(|bid| {
                match targets.get(bid.index()).copied().unwrap_or(BindingTarget::None) {
                    BindingTarget::Symbol(sym_idx) => Some(sym_idx),
                    BindingTarget::ExternalGlobal | BindingTarget::None => None,
                }
            });
            let Some(sym_idx) = sym_opt else {
                continue;
            };
            if let OptBinding::Some(outer_bid) =
                semantic_types::find_shadowed_enclosing(semantic, sid, IdentSlice(name))
                && let Some(BindingTarget::Symbol(outer_sym)) =
                    targets.get(outer_bid.index()).copied()
                && outer_sym != sym_idx
                && let Some(outer_node) = symbols.get(outer_sym.0).map(|sym| sym.primary_node)
                && let Some(inner_sym) = symbols.get_mut(sym_idx.0)
            {
                inner_sym.shadowed_node = SemanticAnchor::Found(outer_node);
            }
        }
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
fn finalize(mut output: DriverOutput<'_>) -> PySemantic {
    let scope_depths = semantic_types::compute_scope_depths(&output.semantic);
    let site_reads_raw = semantic_types::compute_site_reads(
        &output.semantic,
        &output.suppressed_reads,
        &output.extra_reads,
        &output.branch_aliases,
        ReadCountMode::AllReferences,
    );
    let site_value_reads_raw = semantic_types::compute_site_reads(
        &output.semantic,
        &output.suppressed_reads,
        &output.extra_reads,
        &output.branch_aliases,
        ReadCountMode::ValueLoadsOnly,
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

    let site_reads: Vec<AccessCount> = site_reads_raw
        .into_iter()
        .map(|count| AccessCount(i64::try_from(count.0).unwrap_or(i64::MAX)))
        .collect();
    let site_value_reads: Vec<AccessCount> = site_value_reads_raw
        .into_iter()
        .map(|count| AccessCount(i64::try_from(count.0).unwrap_or(i64::MAX)))
        .collect();

    let mut occurrences =
        FxHashMap::with_capacity_and_hasher(output.occurrence_keys.len(), FxBuildHasher);
    let mut occ_symbols =
        FxHashMap::with_capacity_and_hasher(output.occurrence_keys.len(), FxBuildHasher);
    for key in output.occurrence_keys {
        if let Some(rec) = output.occurrences.remove(&key) {
            let final_occ =
                resolve_recorded_occ(rec, &output.semantic, &targets, &output.binding_nodes);
            if let FinalResolution::Symbol(sym_idx) = final_occ.resolution {
                let prev_sym = occ_symbols.insert(key, sym_idx);
                debug_assert!(prev_sym.is_none(), "unique occurrence symbol key");
            }
            let prev = occurrences.insert(key, final_occ);
            debug_assert!(prev.is_none(), "unique occurrence key finalized once");
        }
    }

    let primary_bids: Vec<BindingIdx> = symbols.iter().map(|sym| sym.primary_bid).collect();
    let stable_flags: Vec<Flag> = symbols
        .iter()
        .map(|sym| {
            if sym.additional.is_empty() && sym.writes.0 == 0 && sym.undeleted == Flag::Raised {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        })
        .collect();
    let binding_targets = binding_target::finalize_targets(
        &primary_bids,
        &stable_flags,
        &output.binding_inits,
        &output.qualified,
        &occ_symbols,
    );

    PySemantic {
        scope_depths,
        symbols,
        binding_targets,
        site_reads,
        site_value_reads,
        occurrences,
        node_scopes: output.node_scopes,
        qualified: output.qualified,
    }
}

/// Convert one raw `RecordedOcc` into a finalized `FinalOcc`.
fn resolve_recorded_occ(
    rec: RecordedOcc,
    semantic: &SemanticModel<'_>,
    targets: &[BindingTarget],
    binding_nodes: &FxHashMap<BindingIdx, ScopedSpan>,
) -> FinalOcc {
    match rec.resolution {
        OccResolution::Binding(bid) => {
            if semantic.binding(bid).kind.is_builtin() {
                return FinalOcc {
                    resolution: FinalResolution::Builtin,
                    site: SiteRef::None,
                    decl_node: SemanticAnchor::Absent,
                    access: rec.access,
                };
            }
            let site = if rec.use_site_reads == Flag::Raised {
                SiteRef::Binding(BindingIdx::from(bid))
            } else {
                SiteRef::None
            };
            let decl_node = match binding_nodes.get(&BindingIdx::from(bid)).copied() {
                Some(span) => SemanticAnchor::Found(span),
                None => SemanticAnchor::Absent,
            };
            match targets
                .get(bid.index())
                .copied()
                .unwrap_or(BindingTarget::None)
            {
                BindingTarget::Symbol(symbol) => FinalOcc {
                    resolution: FinalResolution::Symbol(symbol),
                    site,
                    decl_node,
                    access: rec.access,
                },
                BindingTarget::ExternalGlobal => FinalOcc {
                    resolution: FinalResolution::ExternalGlobal,
                    site: SiteRef::None,
                    decl_node: SemanticAnchor::Absent,
                    access: rec.access,
                },
                BindingTarget::None => FinalOcc {
                    resolution: FinalResolution::Unbound,
                    site: SiteRef::None,
                    decl_node: SemanticAnchor::Absent,
                    access: rec.access,
                },
            }
        }
        OccResolution::Builtin => FinalOcc {
            resolution: FinalResolution::Builtin,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
        },
        OccResolution::ExternalGlobal => FinalOcc {
            resolution: FinalResolution::ExternalGlobal,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
        },
        OccResolution::Unbound => FinalOcc {
            resolution: FinalResolution::Unbound,
            site: SiteRef::None,
            decl_node: SemanticAnchor::Absent,
            access: rec.access,
        },
    }
}

#[cfg(test)]
#[path = "semantic_test.rs"]
mod tests;
