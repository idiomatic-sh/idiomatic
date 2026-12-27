//! Lazy binding, symbol, and immutable alias-chain resolution over Oxc's `Semantic`.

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
use ryo_language::{Flag, SyntaxProperty};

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
    Direct(&'ast str),
    /// Constructor target `new <name>` whose `<name>` is borrowed directly from the Oxc arena.
    NewCtor(&'ast str),
}

/// Extract the borrowed textual `BindingTarget` shape without heap allocation.
pub(in super::super) fn target_bytes(resolved: OxcResolvedTarget<'_>) -> TargetBytes<'_> {
    if resolved.depth.0 == 0 {
        return TargetBytes::Absent;
    }
    if let AstKind::IdentifierReference(ident) = resolved.target {
        return TargetBytes::Direct(ident.name.as_str());
    }
    if let AstKind::NewExpression(call) = resolved.target
        && let Expression::Identifier(name) = &call.callee
    {
        return TargetBytes::NewCtor(name.name.as_str());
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
                if BUILTINS.contains(&ident.name.as_str()) {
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
enum AccessCountKind {
    /// Read and type references.
    Reads,
    /// Write references.
    Writes,
}

impl AccessCounts {
    /// Memoize and return a symbol's read or write access count.
    fn cached_access_count(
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
