//! Lazy binding, symbol, and immutable alias-chain resolution over Oxc's `Semantic`.

use super::super::constants::{
    ADDITIONAL, BUILTINS, CATCH, CLASS, ENUM, FUNCTION, IMPORT, IMPORT_EQUALS, INTERFACE,
    NAMESPACE, NEW_PREFIX, PARAMETER, PRIMARY, STRING_TARGET, TEMPLATE_TARGET, TYPE, VARIABLE,
};
use super::super::schemas;
use super::super::types::{
    AccessCount, AccessCounts, HopDepth, OxcFactMiss, OxcNode, OxcResolvedTarget, SourceText,
    SymbolAccess, SymbolLookup,
};
use super::children;
use oxc_ast::AstKind;
use oxc_ast::ast::{BindingPattern, Expression, IdentifierReference};
use oxc_semantic::{Semantic, SymbolId};
use oxc_span::GetSpan as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SemanticEdge};
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};

/// Check whether an `IdentifierReference` is lexically unbound (not shadowed by a local declaration).
pub(super) fn is_unbound_ident(semantic: &Semantic<'_>, ident: &IdentifierReference<'_>) -> Flag {
    if ident.reference_id.get().is_none_or(|ref_id| {
        semantic
            .scoping()
            .get_reference(ref_id)
            .symbol_id()
            .is_none()
    }) {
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

/// Resolve an immutable `const`/unmutated variable initializer chain (unwrapping parentheses).
pub(in super::super) fn resolve_target<'ast>(
    semantic: &Semantic<'ast>,
    mut kind: AstKind<'ast>,
) -> Result<OxcResolvedTarget<'ast>, OxcFactMiss> {
    let scopes = semantic.scoping();
    let mut inline_seen = [SymbolId::from_usize(0); 8];
    let mut inline_len = 0_usize;
    let mut overflow_seen: Vec<SymbolId> = Vec::new();
    let mut depth = 0_i64;
    while let AstKind::IdentifierReference(ident) = kind {
        let Some(sym) = scopes
            .get_reference(ident.reference_id.get().ok_or(OxcFactMiss::Binding)?)
            .symbol_id()
        else {
            break;
        };
        if !scopes.symbol_flags(sym).is_variable() {
            return Err(OxcFactMiss::Binding);
        }
        let AstKind::VariableDeclarator(decl) = semantic.symbol_declaration(sym).kind() else {
            return Err(OxcFactMiss::Binding);
        };
        if !matches!(decl.id, BindingPattern::BindingIdentifier(_)) {
            return Err(OxcFactMiss::Binding);
        }
        let init = decl.init.as_ref().ok_or(OxcFactMiss::Binding)?;
        let unwrapped = init.without_parentheses();
        if decl.span.end != unwrapped.span().end {
            return Err(OxcFactMiss::Binding);
        }
        let next_kind = AstKind::from_expression(unwrapped);
        if !matches!(
            next_kind,
            AstKind::IdentifierReference(_)
                | AstKind::NewExpression(_)
                | AstKind::CallExpression(_)
                | AstKind::RegExpLiteral(_)
                | AstKind::StringLiteral(_)
                | AstKind::TemplateLiteral(_)
        ) {
            return Err(OxcFactMiss::Binding);
        }
        let duplicate = inline_seen
            .get(..inline_len)
            .is_some_and(|slice| slice.contains(&sym))
            || overflow_seen.contains(&sym);
        if duplicate
            || !scopes.symbol_redeclarations(sym).is_empty()
            || scopes.symbol_is_mutated(sym)
        {
            return Err(OxcFactMiss::Binding);
        }
        if let Some(slot) = inline_seen.get_mut(inline_len) {
            *slot = sym;
            inline_len += 1;
        } else {
            overflow_seen.push(sym);
        }
        kind = next_kind;
        depth += 1;
    }
    Ok(OxcResolvedTarget {
        target: kind,
        depth: HopDepth(depth),
    })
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
fn symbol_access(semantic: &Semantic<'_>, kind: AstKind<'_>) -> Result<SymbolAccess, OxcFactMiss> {
    let scopes = semantic.scoping();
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

/// Answer `Binding*` facts directly via Oxc's in-place `reference_id`/`symbol_id` cells.
pub(in super::super) fn binding_fact(
    semantic: &Semantic<'_>,
    kind: AstKind<'_>,
    property: SyntaxProperty,
    counts: &mut AccessCounts,
) -> Result<SyntaxValue, OxcFactMiss> {
    let scopes = semantic.scoping();
    let info = symbol_access(semantic, kind)?;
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
    if property == SyntaxProperty::BindingKind {
        return Ok(SyntaxValue::Text(
            binding_kind_label(semantic, sym).0.into(),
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
        let total = cached_access_count(&mut counts.reads, semantic, sym, AccessCountKind::Reads);
        return Ok(SyntaxValue::Number(total.0.into()));
    }
    if property == SyntaxProperty::BindingWrites {
        let total = cached_access_count(&mut counts.writes, semantic, sym, AccessCountKind::Writes);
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

/// Memoize and return a symbol's read or write access count in `slots`.
fn cached_access_count(
    slots: &mut Vec<AccessCount>,
    semantic: &Semantic<'_>,
    sym: SymbolId,
    kind: AccessCountKind,
) -> AccessCount {
    let scopes = semantic.scoping();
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

/// Locate the canonical tree node at `target` in O(AST depth) via span descent.
pub(in super::super) fn locate_semantic_node<'ast>(
    root: OxcNode<'ast>,
    source_len: Offset,
    target: ByteSpan,
    track_ancestors: Flag,
    ancestors: &mut Vec<OxcNode<'ast>>,
) -> NodeLookup<OxcNode<'ast>> {
    let anc_start = ancestors.len();
    let mut cur = root;
    let mut kids = Vec::with_capacity(16);
    loop {
        if cur.span == target {
            return NodeLookup::Found(cur);
        }
        kids.clear();
        children::push_children(cur, source_len, &mut kids);
        let next_node = kids
            .iter()
            .copied()
            .find(|ch| ch.span.start <= target.start && target.end <= ch.span.end);
        let Some(next) = next_node else {
            ancestors.truncate(anc_start);
            return NodeLookup::Absent;
        };
        if track_ancestors == Flag::Raised {
            ancestors.push(cur);
        }
        cur = next;
    }
}

/// Resolve the declaration or shadowed outer declaration byte span via Oxc's `Scoping`.
pub(in super::super) fn resolve_semantic_target(
    semantic: &Semantic<'_>,
    kind: AstKind<'_>,
    edge: SemanticEdge,
) -> Result<ByteSpan, OxcFactMiss> {
    let scopes = semantic.scoping();
    let info = symbol_access(semantic, kind)?;
    let SymbolLookup::Bound(sym) = info.symbol else {
        return Err(OxcFactMiss::Binding);
    };
    let target_sym = match edge {
        SemanticEdge::Declaration => sym,
        SemanticEdge::Shadowed => {
            let name = scopes.symbol_name(sym);
            let mut found = SymbolLookup::Unbound;
            for anc_scope in scopes.scope_ancestors(scopes.symbol_scope_id(sym)).skip(1) {
                if let Some(outer_sym) = scopes.get_binding(anc_scope, name.into()) {
                    found = SymbolLookup::Bound(outer_sym);
                    break;
                }
            }
            let SymbolLookup::Bound(outer_sym) = found else {
                return Err(OxcFactMiss::Binding);
            };
            outer_sym
        }
    };
    Ok(schemas::byte_span(
        semantic.symbol_declaration(target_sym).span(),
    ))
}

/// Map a declared symbol's flags and declaration AST kind to its canonical binding kind label.
fn binding_kind_label<'a>(semantic: &'a Semantic<'a>, sym: SymbolId) -> SourceText<'a> {
    let flags = semantic.scoping().symbol_flags(sym);
    let decl_kind = semantic.symbol_declaration(sym).kind();
    let label = if let AstKind::VariableDeclarator(decl) = decl_kind {
        decl.kind.as_str()
    } else if matches!(decl_kind, AstKind::ImportNamespaceSpecifier(_)) {
        NAMESPACE
    } else if matches!(
        decl_kind,
        AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_)
    ) {
        PARAMETER
    } else if flags.is_function() {
        FUNCTION
    } else if matches!(decl_kind, AstKind::TSImportEqualsDeclaration(_)) {
        IMPORT_EQUALS
    } else if flags.is_import() {
        IMPORT
    } else if flags.is_class() {
        CLASS
    } else if flags.is_catch_variable() {
        CATCH
    } else if flags.is_enum() {
        ENUM
    } else if flags.is_interface() {
        INTERFACE
    } else if flags.is_type() {
        TYPE
    } else {
        VARIABLE
    };
    SourceText(label)
}
