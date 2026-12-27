//! Unified Python semantic analysis pass over `ruff_python_semantic::SemanticModel`.
//!
//! Replaces hand-rolled LEGB scope, binding, and qualified-name passes with Astral's
//! `ruff_python_semantic` arena model and `ruff_python_stdlib` builtin tables.

use super::super::constants::{ADDITIONAL_DECL, KIND_GLOBAL, PRIMARY_DECL};
use super::super::types::{
    AccessCount, AnnotationOrigin, DeclKind, FactBytesLookup, QualifiedText, ScopeDepth, ScopeIdx,
    ScopedSpan, StringAnnotations, SymbolIdx,
};
use super::binding_target::{self, ResolvedBindingTarget};
use super::semantic_finalize;
use super::semantic_qual;
use super::semantic_types::{BindingIdx, QualPrefix, SemanticAnchor, SemanticTarget};
use super::semantic_visit;
use core::cell::Cell;
use ruff_python_ast::{AnyNodeRef, Mod, PythonVersion};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::SemanticEdge;
use ryo_language::{ByteSpan, Flag, SyntaxProperty};

/// Indexed per-symbol summary aggregated from a `SemanticModel` scope binding chain.
pub(super) struct SymbolSummary {
    /// Earliest declaration span in the owning lexical scope (`start` is `BindingId`).
    pub(super) primary: ByteSpan,
    /// Exact AST anchor of the primary declaration production, if recorded.
    pub(super) primary_node: SemanticAnchor,
    /// Nearest enclosing-scope binding's AST node span shadowed by this symbol, if any.
    pub(super) shadowed_node: SemanticAnchor,
    /// Subsequent declaration spans for the same `(scope, name)` chain.
    pub(super) additional: Vec<ByteSpan>,
    /// Canonical declaration kind from the primary binding.
    pub(super) kind: DeclKind,
    /// Owning lexical scope ordinal.
    pub(super) scope_id: ScopeIdx,
    /// Total resolved reads across every binding site of this symbol.
    pub(super) reads: AccessCount,
    /// Total resolved runtime value loads (excluding `del` targets) across this symbol.
    pub(super) value_reads: AccessCount,
    /// Total write/rebind occurrences after the primary declaration.
    pub(super) writes: AccessCount,
    /// Primary declaration `BindingIdx` for initializer-target resolution.
    pub(super) primary_bid: BindingIdx,
    /// Raised when this symbol is never deleted in its owning scope.
    pub(super) undeleted: Flag,
}

/// Mapping from a `ruff_python_semantic::BindingId` to its finalized `SymbolSummary`.
#[derive(Clone, Copy)]
pub(super) enum BindingTarget {
    /// Binding does not correspond to a user lexical symbol (e.g. builtin or deletion).
    None,
    /// Resolved to lexical symbol `SymbolIdx`.
    Symbol(SymbolIdx),
    /// Explicit `global name` with no static module declaration.
    ExternalGlobal,
}

/// Finalized occurrence record stored per `ScopedSpan`.
#[derive(Clone, Copy)]
pub(super) struct FinalOcc {
    /// Resolution outcome at this AST node.
    pub(super) resolution: FinalResolution,
    /// Specific binding site index when this occurrence is a declaration/write.
    pub(super) site: SiteRef,
    /// Exact reaching binding AST node resolved by `ruff_python_semantic`, if available.
    pub(super) decl_node: SemanticAnchor,
    /// Access mode at this occurrence.
    pub(super) access: BindingAccess,
    /// Compact import/builtin prefix tag for lazy O(1) `QualifiedName` resolution.
    pub(super) qual_prefix: QualPrefix,
}

/// Whether a finalized occurrence points to a concrete `BindingId` site.
#[derive(Clone, Copy)]
pub(super) enum SiteRef {
    /// Read or unresolved occurrence (reports symbol-level read count).
    None,
    /// Declaration/write occurrence (reports site-specific read count).
    Binding(BindingIdx),
}

/// Finalized resolution outcome for one binding occurrence.
#[derive(Clone, Copy)]
pub(super) enum FinalResolution {
    /// Resolved to concrete lexical symbol `SymbolIdx`.
    Symbol(SymbolIdx),
    /// Resolved to a Python builtin.
    Builtin,
    /// Resolved to an explicit `global` name without a static module binding.
    ExternalGlobal,
    /// Unbound name.
    Unbound,
}

/// Single-slot inline cache avoiding repeated `FxHashMap` probes on the same AST node.
#[derive(Clone, Copy)]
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

/// Lazily built per-file Python semantic tables backed by `ruff_python_semantic::SemanticModel`.
pub(in super::super) struct PySemantic {
    /// Lexical nesting depth indexed by `ScopeId::index()`.
    pub(super) scope_depths: Vec<ScopeDepth>,
    /// Finalized per-symbol summaries.
    pub(super) symbols: Vec<SymbolSummary>,
    /// Finalized stable targets indexed by `SymbolIdx::0`.
    pub(super) binding_targets: Vec<ResolvedBindingTarget>,
    /// Per-`BindingId` finalized site read counts (loads + deletes).
    pub(super) site_reads: Vec<AccessCount>,
    /// Per-`BindingId` finalized site value-read counts (loads only).
    pub(super) site_value_reads: Vec<AccessCount>,
    /// Finalized binding occurrences keyed by collision-free `SemanticTarget`.
    pub(super) occurrences: FxHashMap<SemanticTarget, FinalOcc>,
    /// Owning lexical scope ordinal keyed by `ScopedSpan`.
    pub(super) node_scopes: FxHashMap<ScopedSpan, ScopeIdx>,
    /// Interned import prefixes referenced by `FinalOcc::qual_prefix`.
    pub(super) import_prefixes: Vec<QualifiedText>,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: [u64; 4],
    /// Inline 1-entry lookup cache for consecutive semantic property queries on the same node.
    pub(super) last_occ: Cell<LastOccCache>,
}

impl PySemantic {
    /// Build unified semantic, binding, scope, and qualified-name tables for one Python module.
    pub(in super::super) fn build(
        module: &Mod,
        source_type: ruff_python_ast::PySourceType,
        target_version: PythonVersion,
        annotations: &StringAnnotations,
    ) -> Self {
        semantic_finalize::finalize(semantic_visit::run(
            module,
            source_type,
            target_version,
            annotations,
        ))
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
        if let Some(occ) = self.occurrences.get(&key).copied() {
            self.last_occ.set(LastOccCache::Found(key, occ));
            OccLookup::Found(occ)
        } else {
            self.last_occ.set(LastOccCache::Absent(key));
            OccLookup::Absent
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
            &self.import_prefixes,
            &self.qual_head_bloom,
            |head_key| match self.lookup_occ(head_key) {
                OccLookup::Found(occ) => occ.qual_prefix,
                OccLookup::Absent => QualPrefix::None,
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
        match occ.resolution {
            FinalResolution::Symbol(idx) => self
                .symbols
                .get(idx.0)
                .map_or(FactBytesLookup::Absent, |sym| {
                    FactBytesLookup::Found(inspect(<&'static str>::from(sym.kind).as_bytes()))
                }),
            FinalResolution::ExternalGlobal => {
                FactBytesLookup::Found(inspect(KIND_GLOBAL.as_bytes()))
            }
            FinalResolution::Builtin | FinalResolution::Unbound => FactBytesLookup::Absent,
        }
    }

    /// Answer `SyntaxProperty::QualifiedName` lazily for `ExprName` / `ExprAttribute`.
    pub(in super::super) fn qualified_name(
        &self,
        ast: AnyNodeRef<'_>,
        origin: AnnotationOrigin,
    ) -> SyntaxValue {
        semantic_qual::resolve_ast_qualified(ast, origin, &self.import_prefixes, |head_key| {
            match self.lookup_occ(head_key) {
                OccLookup::Found(occ) => occ.qual_prefix,
                OccLookup::Absent => QualPrefix::None,
            }
        })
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
        let FinalResolution::Symbol(sym_idx) = occ.resolution else {
            return SemanticAnchor::Absent;
        };
        let Some(sym) = self.symbols.get(sym_idx.0) else {
            return SemanticAnchor::Absent;
        };
        match edge {
            SemanticEdge::Declaration => match occ.decl_node {
                SemanticAnchor::Found(node) => SemanticAnchor::Found(node),
                SemanticAnchor::Absent => sym.primary_node,
            },
            SemanticEdge::Shadowed => sym.shadowed_node,
        }
    }

    /// Answer a `Binding*` or `ScopeId` property for `key`.
    pub(in super::super) fn query(
        &self,
        key: SemanticTarget,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        if property == SyntaxProperty::ScopeId {
            return match self.node_scopes.get(&key.span) {
                Some(&sid) => i64::try_from(sid.0)
                    .map_or(SyntaxValue::Absent, |num| SyntaxValue::Number(num.into())),
                None => SyntaxValue::Absent,
            };
        }
        let OccLookup::Found(occ) = self.lookup_occ(key) else {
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

#[cfg(test)]
#[path = "semantic_test.rs"]
mod tests;
