//! Stable initializer-target resolution for `SyntaxProperty::BindingTarget` in Python.

use super::super::constants::TARGET_STRING;
use super::super::types::{AnnotationOrigin, QualifiedText, ScopedSpan, SymbolIdx};
use super::semantic_types::{self, BindingIdx};
use ruff_python_ast::Expr;
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::{ByteSpan, Flag};

/// Maximum alias-chain hops allowed when resolving `SyntaxProperty::BindingTarget`.
const MAX_TARGET_HOPS: usize = 16;

/// Captured initializer shape for an assignment binding (`x = expr`, `x: T = expr`, `x := expr`).
#[derive(Clone, Debug)]
pub(super) enum BindingInit {
    /// Initialized from a `Name` or `Attribute` expression (possible alias or qualified symbol).
    Alias {
        /// Scoped span of the RHS expression.
        rhs: ScopedSpan,
        /// Bare identifier spelling when the RHS is a direct `Expr::Name`.
        direct_name: DirectName,
    },
    /// Initialized from a call expression whose callee is a `Name` or `Attribute`.
    Call {
        /// Scoped span of the callee expression.
        func: ScopedSpan,
        /// Bare identifier spelling when the callee is a direct `Expr::Name`.
        direct_name: DirectName,
    },
    /// Initialized from a string literal.
    StringLiteral(ByteSpan),
}

/// Optional bare identifier spelling attached to a `Name` expression (zero bare `Option`).
#[derive(Clone, Debug)]
pub(super) enum DirectName {
    /// Expression is an attribute chain rather than a single bare name.
    None,
    /// Bare identifier text.
    Ident(Box<str>),
}

/// Finalized stable target computed for an unreassigned Python lexical symbol.
#[derive(Clone, Debug)]
pub(super) enum ResolvedBindingTarget {
    /// Symbol is reassigned, deleted, or initialized from a non-target expression.
    Absent,
    /// Stable qualified/symbolic target name (e.g. `typing.NewType`, `builtins.dict`, `os.path.join`).
    Text(QualifiedText),
    /// Stable string literal initializer span.
    StringLiteral(ByteSpan),
}

/// Classify a RHS initializer expression into `BindingInit` when it carries a stable target shape.
pub(super) fn classify_init(origin: AnnotationOrigin, expr: &Expr) -> InitCapture {
    if let Expr::Name(name) = expr {
        InitCapture::Captured(BindingInit::Alias {
            rhs: semantic_types::scoped_span(origin, name.range()),
            direct_name: DirectName::Ident(name.id.as_str().into()),
        })
    } else if let Expr::Attribute(attr) = expr {
        InitCapture::Captured(BindingInit::Alias {
            rhs: semantic_types::scoped_span(origin, attr.range()),
            direct_name: DirectName::None,
        })
    } else if let Expr::Call(call) = expr {
        if let Expr::Name(name) = call.func.as_ref() {
            InitCapture::Captured(BindingInit::Call {
                func: semantic_types::scoped_span(origin, name.range()),
                direct_name: DirectName::Ident(name.id.as_str().into()),
            })
        } else if let Expr::Attribute(attr) = call.func.as_ref() {
            InitCapture::Captured(BindingInit::Call {
                func: semantic_types::scoped_span(origin, attr.range()),
                direct_name: DirectName::None,
            })
        } else {
            InitCapture::None
        }
    } else if let Expr::StringLiteral(lit) = expr {
        InitCapture::Captured(BindingInit::StringLiteral(semantic_types::span_of(
            lit.range(),
        )))
    } else {
        InitCapture::None
    }
}

/// Outcome of inspecting an assignment RHS for `BindingInit` capture.
pub(super) enum InitCapture {
    /// RHS does not represent a trackable target initializer.
    None,
    /// RHS captured as `BindingInit`.
    Captured(BindingInit),
}

/// Resolve `ResolvedBindingTarget` for every finalized symbol in `symbols`.
pub(super) fn finalize_targets(
    primary_bids: &[BindingIdx],
    stable_flags: &[Flag],
    binding_inits: &FxHashMap<BindingIdx, BindingInit>,
    qualified: &FxHashMap<ScopedSpan, QualifiedText>,
    occ_symbols: &FxHashMap<ScopedSpan, SymbolIdx>,
) -> Vec<ResolvedBindingTarget> {
    let count = primary_bids.len();
    let mut resolved = Vec::with_capacity(count);
    for idx in 0..count {
        let target = resolve_symbol_target(
            SymbolIdx(idx),
            primary_bids,
            stable_flags,
            binding_inits,
            qualified,
            occ_symbols,
        );
        resolved.push(target);
    }
    resolved
}

/// Convert a finalized `ResolvedBindingTarget` into a Ryo `SyntaxValue`.
pub(super) fn to_syntax_value(target: &ResolvedBindingTarget) -> SyntaxValue {
    match target {
        ResolvedBindingTarget::Absent => SyntaxValue::Absent,
        ResolvedBindingTarget::Text(name) => SyntaxValue::Text(name.0.as_ref().into()),
        ResolvedBindingTarget::StringLiteral(span) => SyntaxValue::Items(Box::new([SyntaxItem {
            span: *span,
            key: SyntaxItemKey::Text(TARGET_STRING.into()),
        }])),
    }
}

/// Follow unreassigned alias chains from `start_sym` to its terminal `ResolvedBindingTarget`.
fn resolve_symbol_target(
    start_sym: SymbolIdx,
    primary_bids: &[BindingIdx],
    stable_flags: &[Flag],
    binding_inits: &FxHashMap<BindingIdx, BindingInit>,
    qualified: &FxHashMap<ScopedSpan, QualifiedText>,
    occ_symbols: &FxHashMap<ScopedSpan, SymbolIdx>,
) -> ResolvedBindingTarget {
    let mut seen = [SymbolIdx(usize::MAX); MAX_TARGET_HOPS];
    let mut seen_len = 0_usize;
    let mut cur = start_sym;
    loop {
        if stable_flags.get(cur.0).copied() != Some(Flag::Raised) {
            return ResolvedBindingTarget::Absent;
        }
        if seen.get(..seen_len).is_some_and(|slice| slice.contains(&cur)) {
            return ResolvedBindingTarget::Absent;
        }
        let Some(slot) = seen.get_mut(seen_len) else {
            return ResolvedBindingTarget::Absent;
        };
        *slot = cur;
        seen_len += 1;

        let Some(&bid) = primary_bids.get(cur.0) else {
            return ResolvedBindingTarget::Absent;
        };
        let Some(init) = binding_inits.get(&bid) else {
            return ResolvedBindingTarget::Absent;
        };
        match init {
            BindingInit::StringLiteral(span) => {
                return ResolvedBindingTarget::StringLiteral(*span);
            }
            BindingInit::Alias { rhs, direct_name } => {
                if let Some(qname) = qualified.get(rhs) {
                    return ResolvedBindingTarget::Text(qname.clone());
                }
                if let Some(&next_sym) = occ_symbols.get(rhs)
                    && next_sym != cur
                    && stable_flags.get(next_sym.0).copied() == Some(Flag::Raised)
                    && primary_bids
                        .get(next_sym.0)
                        .is_some_and(|next_bid| binding_inits.contains_key(next_bid))
                {
                    cur = next_sym;
                    continue;
                }
                return match direct_name {
                    DirectName::Ident(text) => {
                        ResolvedBindingTarget::Text(QualifiedText(text.clone()))
                    }
                    DirectName::None => ResolvedBindingTarget::Absent,
                };
            }
            BindingInit::Call { func, direct_name } => {
                if let Some(qname) = qualified.get(func) {
                    return ResolvedBindingTarget::Text(qname.clone());
                }
                if let Some(&callee_sym) = occ_symbols.get(func)
                    && callee_sym != cur
                {
                    let callee_target = resolve_symbol_target(
                        callee_sym,
                        primary_bids,
                        stable_flags,
                        binding_inits,
                        qualified,
                        occ_symbols,
                    );
                    if let ResolvedBindingTarget::Text(name) = callee_target {
                        return ResolvedBindingTarget::Text(name);
                    }
                }
                return match direct_name {
                    DirectName::Ident(text) => {
                        ResolvedBindingTarget::Text(QualifiedText(text.clone()))
                    }
                    DirectName::None => ResolvedBindingTarget::Absent,
                };
            }
        }
    }
}
