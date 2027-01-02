//! Lazy binding, symbol, and immutable alias-chain resolution over Oxc's `Scoping`.

use super::super::constants::{
    ADDITIONAL, BUILTINS, NEW_PREFIX, PRIMARY, STRING_TARGET, TEMPLATE_TARGET,
};
use super::super::schemas;
use super::super::types::{
    AccessCount, AccessCounts, OxcFactMiss, OxcResolvedTarget, SourceText, SymbolAccess,
    SymbolLookup,
};
use oxc_ast::AstKind;
use oxc_ast::ast::{Expression, IdentifierReference};
use oxc_semantic::{Scoping, SymbolId};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SEMANTIC_SUMMARY_EMPTY, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
    SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
    SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
    SemanticSummaryMask,
};
use ryo_language::{Flag, SyntaxProperty};

/// Check whether `name` is an ECMAScript built-in global value using O(log N) binary search.
#[inline]
pub(super) fn is_builtin_name(name: SourceText<'_>) -> Flag {
    if BUILTINS.binary_search(&name.0).is_ok() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check whether an `IdentifierReference` is lexically unbound (not shadowed by a local declaration).
pub(super) fn is_unbound_ident(scopes: &Scoping, ident: &IdentifierReference<'_>) -> Flag {
    if ident
        .reference_id
        .get()
        .is_none_or(|ref_id| scopes.get_reference(ref_id).symbol_id().is_none())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Decoded static string content of a string literal or no-substitution template literal.
pub(in super::super) fn decoded_string(kind: AstKind<'_>) -> Result<SourceText<'_>, OxcFactMiss> {
    if let AstKind::StringLiteral(lit) = kind {
        return Ok(SourceText(lit.value.as_str()));
    }
    if let AstKind::TemplateLiteral(tpl) = kind
        && tpl.is_no_substitution_template()
        && let Some(cooked) = tpl
            .quasis
            .first()
            .and_then(|quasi| quasi.value.cooked.as_ref())
    {
        return Ok(SourceText(cooked.as_str()));
    }
    Err(OxcFactMiss::Dynamic)
}

/// Borrowed textual `BindingTarget` form for zero-alloc `with_fact_bytes`.
#[derive(Clone, Copy)]
pub(in super::super) enum TargetBytes<'ast> {
    /// Target is absent or non-textual (`SyntaxValue::Items` for string/template literals).
    Absent,
    /// Bare identifier target slice borrowed directly from the Oxc arena.
    Direct(SourceText<'ast>),
    /// Constructor target `new <name>` whose `<name>` is borrowed directly from the Oxc arena.
    NewCtor(SourceText<'ast>),
}

/// Extract the borrowed textual `BindingTarget` shape without heap allocation.
pub(in super::super) fn target_bytes(resolved: OxcResolvedTarget<'_>) -> TargetBytes<'_> {
    if resolved.depth.0 == 0 {
        return TargetBytes::Absent;
    }
    if let AstKind::IdentifierReference(ident) = resolved.target {
        return TargetBytes::Direct(SourceText(ident.name.as_str()));
    }
    if let AstKind::NewExpression(call) = resolved.target
        && let Expression::Identifier(name) = &call.callee
    {
        return TargetBytes::NewCtor(SourceText(name.name.as_str()));
    }
    TargetBytes::Absent
}

/// Format `BindingTarget` for a resolved initializer chain.
pub(in super::super) fn target_value(
    resolved: OxcResolvedTarget<'_>,
) -> Result<SyntaxValue, OxcFactMiss> {
    if resolved.depth.0 == 0 {
        return Err(OxcFactMiss::Binding);
    }
    if let AstKind::IdentifierReference(ident) = resolved.target {
        return Ok(SyntaxValue::Text(ident.name.as_str().into()));
    }
    if let AstKind::NewExpression(call) = resolved.target {
        let Expression::Identifier(name) = &call.callee else {
            return Err(OxcFactMiss::Binding);
        };
        let mut text = String::with_capacity(NEW_PREFIX.len() + name.name.len());
        text.push_str(NEW_PREFIX);
        text.push_str(name.name.as_str());
        return Ok(SyntaxValue::Text(text.into()));
    }
    let key = if matches!(resolved.target, AstKind::StringLiteral(_)) {
        STRING_TARGET
    } else if matches!(resolved.target, AstKind::TemplateLiteral(_)) {
        TEMPLATE_TARGET
    } else {
        return Err(OxcFactMiss::Binding);
    };
    Ok(SyntaxValue::Items(Box::new([SyntaxItem {
        span: schemas::byte_span(resolved.target.span()),
        key: SyntaxItemKey::Text(key.into()),
    }])))
}

/// Resolve the symbol and access classification for an identifier reference or binding.
pub(super) fn symbol_access(
    scopes: &Scoping,
    kind: AstKind<'_>,
) -> Result<SymbolAccess, OxcFactMiss> {
    if let AstKind::IdentifierReference(ident) = kind {
        let reference = scopes.get_reference(ident.reference_id.get().ok_or(OxcFactMiss::Binding)?);
        let access = match (reference.is_read(), reference.is_write()) {
            (true, true) => BindingAccess::ReadWrite,
            (false, true) => BindingAccess::Write,
            (true, false) => BindingAccess::Read,
            (false, false) => BindingAccess::Type,
        };
        let symbol = reference
            .symbol_id()
            .map_or(SymbolLookup::Unbound, SymbolLookup::Bound);
        return Ok(SymbolAccess { symbol, access });
    }
    if let AstKind::BindingIdentifier(ident) = kind {
        let symbol = ident
            .symbol_id
            .get()
            .map_or(SymbolLookup::Unbound, SymbolLookup::Bound);
        return Ok(SymbolAccess {
            symbol,
            access: BindingAccess::Declaration,
        });
    }
    Err(OxcFactMiss::Binding)
}

/// Answer `Scoping`-only `Binding*` facts directly via Oxc's in-place `reference_id`/`symbol_id` cells.
pub(in super::super) fn scoping_binding_fact(
    scopes: &Scoping,
    kind: AstKind<'_>,
    property: SyntaxProperty,
    counts: &mut AccessCounts,
) -> Result<SyntaxValue, OxcFactMiss> {
    let info = symbol_access(scopes, kind)?;
    if property == SyntaxProperty::BindingAccess {
        return Ok(SyntaxValue::BindingAccess(info.access));
    }
    let SymbolLookup::Bound(sym) = info.symbol else {
        if property == SyntaxProperty::BindingState
            && let AstKind::IdentifierReference(ident) = kind
        {
            return Ok(SyntaxValue::BindingState(
                if is_builtin_name(SourceText(ident.name.as_str())) == Flag::Raised {
                    BindingState::Builtin
                } else {
                    BindingState::Unbound
                },
            ));
        }
        return Err(OxcFactMiss::Binding);
    };
    if property == SyntaxProperty::BindingDeclaration {
        let primary = scopes.symbol_span(sym);
        let iter = std::iter::once(primary).chain(
            scopes
                .symbol_redeclarations(sym)
                .iter()
                .map(|decl| decl.span)
                .filter(|span| *span != primary),
        );
        return Ok(SyntaxValue::Items(
            iter.map(|span| SyntaxItem {
                span: schemas::byte_span(span),
                key: SyntaxItemKey::Text(if span == primary { PRIMARY } else { ADDITIONAL }.into()),
            })
            .collect(),
        ));
    }
    if property == SyntaxProperty::BindingValueReads {
        return Ok(SyntaxValue::Number(
            scopes
                .get_resolved_references(sym)
                .map(|ref_item| i64::from(ref_item.is_read() && !ref_item.is_type()))
                .sum::<i64>()
                .into(),
        ));
    }
    if property == SyntaxProperty::BindingId {
        return Ok(SyntaxValue::Number(
            i64::from(scopes.symbol_span(sym).start).into(),
        ));
    }
    if property == SyntaxProperty::BindingState {
        return Ok(SyntaxValue::BindingState(
            if scopes.symbol_redeclarations(sym).is_empty() {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            },
        ));
    }
    if property == SyntaxProperty::BindingReads {
        let total = counts.cached_access_count(scopes, sym, AccessCountKind::Reads);
        return Ok(SyntaxValue::Number(total.0.into()));
    }
    if property == SyntaxProperty::BindingWrites {
        let total = counts.cached_access_count(scopes, sym, AccessCountKind::Writes);
        return Ok(SyntaxValue::Number(total.0.into()));
    }
    Err(OxcFactMiss::Binding)
}

/// Which reference-access counter to compute for a symbol.
#[derive(Clone, Copy)]
pub(super) enum AccessCountKind {
    /// Read and type references.
    Reads,
    /// Write references.
    Writes,
}

impl AccessCounts {
    /// Memoize and return a symbol's read or write access count.
    pub(super) fn cached_access_count(
        &mut self,
        scopes: &Scoping,
        sym: SymbolId,
        kind: AccessCountKind,
    ) -> AccessCount {
        let slots = match kind {
            AccessCountKind::Reads => &mut self.reads,
            AccessCountKind::Writes => &mut self.writes,
        };
        let idx = sym.index();
        if slots.is_empty() {
            slots.resize(scopes.symbols_len(), AccessCount(-1));
        }
        let compute = || match kind {
            AccessCountKind::Reads => scopes
                .get_resolved_references(sym)
                .map(|ref_item| i64::from(ref_item.is_read() || ref_item.is_type()))
                .sum(),
            AccessCountKind::Writes => scopes
                .get_resolved_references(sym)
                .map(|ref_item| i64::from(ref_item.is_write()))
                .sum(),
        };
        if let Some(slot) = slots.get_mut(idx) {
            if slot.0 < 0 {
                slot.0 = compute();
            }
            *slot
        } else {
            AccessCount(compute())
        }
    }
}

/// Compute one symbol's reference-based summary bits in a bounded single scan.
fn symbol_reference_bits(scoping: &Scoping, sym: SymbolId) -> SemanticSummaryMask {
    let mut bits = SEMANTIC_SUMMARY_EMPTY.0;
    let mut reads = 0_u32;
    let mut value_reads = 0_u32;
    let mut writes = 0_u32;
    for ref_item in scoping.get_resolved_references(sym) {
        if ref_item.is_read() || ref_item.is_type() {
            reads = reads.saturating_add(1_u32);
        }
        if ref_item.is_read() && !ref_item.is_type() {
            value_reads = value_reads.saturating_add(1_u32);
        }
        if ref_item.is_write() {
            writes = writes.saturating_add(1_u32);
        }
    }
    if reads == 0_u32 {
        bits |= SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING.0;
        if writes > 0_u32 {
            bits |= SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ.0;
        }
    } else if reads == 1_u32 {
        bits |= SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING.0;
    } else {
        // Two or more reads.
    }
    if value_reads == 0_u32 {
        bits |= SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING.0;
    }
    SemanticSummaryMask(bits)
}

/// Whether `sym` has at least one non-type value read reference in `scoping`.
#[inline]
pub(in super::super) fn symbol_has_value_read(scoping: &Scoping, sym: SymbolId) -> Flag {
    if scoping
        .get_resolved_references(sym)
        .any(|ref_item| ref_item.is_read() && !ref_item.is_type())
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Check whether `sym` shadows an identically named binding in any enclosing lexical scope.
fn is_symbol_shadowed(scoping: &Scoping, sym: SymbolId) -> Flag {
    let name = scoping.symbol_name(sym);
    for anc_scope in scoping
        .scope_ancestors(scoping.symbol_scope_id(sym))
        .skip(1)
    {
        if scoping.get_binding(anc_scope, name.into()).is_some() {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Compute a sound file-level [`SemanticSummaryMask`] from `Scoping` alone (never building `oxc_cfg`).
///
/// Conservatively raises `HAS_UNREACHABLE_FLOW` and `HAS_IMPLICIT_RETURN` so CFG construction
/// remains strictly lazy on demand.
pub(in super::super) fn compute_semantic_summary(scoping: &Scoping) -> SemanticSummaryMask {
    let mut summary =
        SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW.0 | SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN.0;
    for sym in scoping.symbol_ids() {
        summary |= symbol_reference_bits(scoping, sym).0;
        if !scoping.symbol_redeclarations(sym).is_empty() {
            summary |= SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING.0;
        }
        if (summary & SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0)
            != SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0
            && is_symbol_shadowed(scoping, sym) == Flag::Raised
        {
            summary |= SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0;
        }
    }
    if scoping
        .root_unresolved_references()
        .keys()
        .any(|name| BUILTINS.binary_search(&name.as_str()).is_err())
    {
        summary |= SEMANTIC_SUMMARY_HAS_UNBOUND_NAME.0;
    }
    SemanticSummaryMask(summary)
}
