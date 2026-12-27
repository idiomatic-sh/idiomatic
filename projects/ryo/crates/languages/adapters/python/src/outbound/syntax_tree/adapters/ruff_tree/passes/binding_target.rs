//! Stable initializer-target resolution for `SyntaxProperty::BindingTarget` in Python.

use super::super::constants::TARGET_STRING;
use super::super::types::{AnnotationOrigin, QualifiedText, ScopedSpan, SymbolIdx};
use super::semantic_types::{self, BindingIdx, QualMatch};
use compact_str::CompactString;
use ruff_python_ast::Expr;
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};

/// Maximum alias-chain hops allowed when resolving `SyntaxProperty::BindingTarget`.
const MAX_TARGET_HOPS: usize = 16;

/// Whether a lexical symbol is never reassigned or deleted after its initial binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingStability {
    /// Symbol has additional writes, deletions, or rebindings.
    Unstable,
    /// Symbol is bound once and never modified or deleted.
    Stable,
}

/// Whether a symbol has already been visited while walking an alias chain.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitCheck {
    /// Symbol has not been visited on the active path.
    Fresh,
    /// Symbol already appears on the active path (cycle).
    Cycle,
}

/// Expected target shape during iterative alias/callee resolution.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetExpectation {
    /// Accept either a symbolic text target or a string literal span.
    Any,
    /// Resolving a call callee: accept only a symbolic text target (fall back otherwise).
    TextOnly,
}

/// Fallback direct callee name retained while chasing call-chain targets.
#[derive(Clone, Copy)]
enum DirectFallback<'a> {
    /// No fallback direct callee name recorded.
    None,
    /// Direct identifier name to return if callee target resolution yields no symbolic text.
    Ident(&'a CompactString),
}

/// Outcome of the iterative alias-chain loop before materializing any borrowed identifier clone.
enum ChainOutcome<'a> {
    /// No stable target found.
    Absent,
    /// Owned qualified target name resolved via semantic prefix lookup.
    Owned(QualifiedText),
    /// Borrowed direct identifier name to clone once outside the loop.
    Borrowed(&'a CompactString),
    /// Stable string literal initializer span.
    StringLiteral(ByteSpan),
}

/// Captured `Name` / `Attribute` chain rooted at an `Expr::Name` for lazy qualified resolution.
#[derive(Clone, Debug)]
pub(super) struct QualChain {
    /// Root `Expr::Name` span within its owning AST.
    pub(super) head: ScopedSpan,
    /// Root identifier text.
    pub(super) head_name: CompactString,
    /// Trailing attribute segment names in source order (`[]` for bare `Expr::Name`).
    pub(super) attrs: Box<[CompactString]>,
}

/// Closed optional `SymbolIdx` returned by symbol lookup callbacks.
#[derive(Clone, Copy)]
pub(super) enum SymbolLookup {
    /// Expression span does not resolve to a lexical symbol.
    Absent,
    /// Resolved lexical symbol index.
    Found(SymbolIdx),
}

/// Captured initializer shape for an assignment binding (`x = expr`, `x: T = expr`, `x := expr`).
#[derive(Clone, Debug)]
pub(super) enum BindingInit {
    /// Initialized from a `Name` or `Attribute` expression (possible alias or qualified symbol).
    Alias {
        /// Scoped span of the RHS expression.
        rhs: ScopedSpan,
        /// Captured `Name`/`Attribute` chain when rooted at an `Expr::Name`.
        chain: InitChain,
        /// Bare identifier spelling when the RHS is a direct `Expr::Name`.
        direct_name: DirectName,
    },
    /// Initialized from a call expression whose callee is a `Name` or `Attribute`.
    Call {
        /// Scoped span of the callee expression.
        func: ScopedSpan,
        /// Captured `Name`/`Attribute` chain when rooted at an `Expr::Name`.
        chain: InitChain,
        /// Bare identifier spelling when the callee is a direct `Expr::Name`.
        direct_name: DirectName,
    },
    /// Initialized from a string literal.
    StringLiteral(ByteSpan),
}

/// Optional `QualChain` attached to an initializer expression (zero bare `Option`).
#[derive(Clone, Debug)]
pub(super) enum InitChain {
    /// Expression is not rooted at a simple `Expr::Name`.
    None,
    /// Expression chain rooted at an `Expr::Name`.
    Chain(QualChain),
}

/// Optional bare identifier spelling attached to a `Name` expression (zero bare `Option`).
#[derive(Clone, Debug)]
pub(super) enum DirectName {
    /// Expression is an attribute chain rather than a single bare name.
    None,
    /// Bare identifier text.
    Ident(CompactString),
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

/// Extract a `QualChain` from a `Name` or `Attribute` chain rooted at an `Expr::Name`.
fn extract_chain(origin: AnnotationOrigin, mut expr: &Expr) -> InitChain {
    let mut attrs: Vec<CompactString> = Vec::new();
    while let Expr::Attribute(attr) = expr {
        attrs.push(attr.attr.as_str().into());
        expr = attr.value.as_ref();
    }
    let Expr::Name(name) = expr else {
        return InitChain::None;
    };
    attrs.reverse();
    InitChain::Chain(QualChain {
        head: semantic_types::scoped_span(origin, name.range()),
        head_name: name.id.as_str().into(),
        attrs: attrs.into_boxed_slice(),
    })
}

/// Classify a RHS initializer expression into `BindingInit` when it carries a stable target shape.
pub(super) fn classify_init(origin: AnnotationOrigin, expr: &Expr) -> InitCapture {
    if let Expr::Name(name) = expr {
        InitCapture::Captured(BindingInit::Alias {
            rhs: semantic_types::scoped_span(origin, name.range()),
            chain: extract_chain(origin, expr),
            direct_name: DirectName::Ident(name.id.as_str().into()),
        })
    } else if let Expr::Attribute(attr) = expr {
        InitCapture::Captured(BindingInit::Alias {
            rhs: semantic_types::scoped_span(origin, attr.range()),
            chain: extract_chain(origin, expr),
            direct_name: DirectName::None,
        })
    } else if let Expr::Call(call) = expr {
        if let Expr::Name(name) = call.func.as_ref() {
            InitCapture::Captured(BindingInit::Call {
                func: semantic_types::scoped_span(origin, name.range()),
                chain: extract_chain(origin, call.func.as_ref()),
                direct_name: DirectName::Ident(name.id.as_str().into()),
            })
        } else if let Expr::Attribute(attr) = call.func.as_ref() {
            InitCapture::Captured(BindingInit::Call {
                func: semantic_types::scoped_span(origin, attr.range()),
                chain: extract_chain(origin, call.func.as_ref()),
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
    stability: &[BindingStability],
    binding_inits: &FxHashMap<BindingIdx, BindingInit>,
    resolve_qual: &impl Fn(&QualChain) -> QualMatch,
    occ_symbol: &impl Fn(ScopedSpan) -> SymbolLookup,
) -> Vec<ResolvedBindingTarget> {
    let count = primary_bids.len();
    let mut resolved = Vec::with_capacity(count);
    for idx in 0..count {
        let target = resolve_symbol_target(
            SymbolIdx(idx),
            primary_bids,
            stability,
            binding_inits,
            resolve_qual,
            occ_symbol,
        );
        resolved.push(target);
    }
    resolved
}

/// Convert a finalized `ResolvedBindingTarget` into a Ryo `SyntaxValue`.
pub(super) fn to_syntax_value(target: &ResolvedBindingTarget) -> SyntaxValue {
    match target {
        ResolvedBindingTarget::Absent => SyntaxValue::Absent,
        ResolvedBindingTarget::Text(name) => SyntaxValue::Text(name.0.as_str().into()),
        ResolvedBindingTarget::StringLiteral(span) => SyntaxValue::Items(Box::new([SyntaxItem {
            span: *span,
            key: SyntaxItemKey::Text(TARGET_STRING.into()),
        }])),
    }
}

/// Check whether `cur` already exists in the bounded prefix `seen[..seen_len]`.
fn check_cycle(seen: &[SymbolIdx], cur: SymbolIdx) -> VisitCheck {
    if seen.contains(&cur) {
        VisitCheck::Cycle
    } else {
        VisitCheck::Fresh
    }
}

/// Materialize a `DirectFallback` into a `ChainOutcome`.
fn fallback_outcome(fallback: DirectFallback<'_>) -> ChainOutcome<'_> {
    match fallback {
        DirectFallback::Ident(text) => ChainOutcome::Borrowed(text),
        DirectFallback::None => ChainOutcome::Absent,
    }
}

/// Follow unreassigned alias and call chains iteratively from `start_sym` to its terminal target.
fn resolve_symbol_target(
    start_sym: SymbolIdx,
    primary_bids: &[BindingIdx],
    stability: &[BindingStability],
    binding_inits: &FxHashMap<BindingIdx, BindingInit>,
    resolve_qual: &impl Fn(&QualChain) -> QualMatch,
    occ_symbol: &impl Fn(ScopedSpan) -> SymbolLookup,
) -> ResolvedBindingTarget {
    let mut seen = [SymbolIdx(usize::MAX); MAX_TARGET_HOPS];
    let mut seen_len = 0_usize;
    let mut cur = start_sym;
    let mut expect = TargetExpectation::Any;
    let mut call_fallback = DirectFallback::None;

    let outcome = loop {
        if stability.get(cur.0).copied() != Some(BindingStability::Stable) {
            break fallback_outcome(call_fallback);
        }
        if seen
            .get(..seen_len)
            .is_some_and(|slice| check_cycle(slice, cur) == VisitCheck::Cycle)
        {
            break fallback_outcome(call_fallback);
        }
        let Some(slot) = seen.get_mut(seen_len) else {
            break fallback_outcome(call_fallback);
        };
        *slot = cur;
        seen_len += 1;

        let Some(&bid) = primary_bids.get(cur.0) else {
            break fallback_outcome(call_fallback);
        };
        let Some(init) = binding_inits.get(&bid) else {
            break fallback_outcome(call_fallback);
        };
        match init {
            BindingInit::StringLiteral(span) => {
                if expect == TargetExpectation::TextOnly {
                    break fallback_outcome(call_fallback);
                }
                break ChainOutcome::StringLiteral(*span);
            }
            BindingInit::Alias {
                rhs,
                chain,
                direct_name,
            } => {
                if let InitChain::Chain(qual_chain) = chain
                    && let QualMatch::Found(qname) = resolve_qual(qual_chain)
                {
                    break ChainOutcome::Owned(qname);
                }
                if let SymbolLookup::Found(next_sym) = occ_symbol(*rhs)
                    && next_sym != cur
                    && stability.get(next_sym.0).copied() == Some(BindingStability::Stable)
                    && primary_bids
                        .get(next_sym.0)
                        .is_some_and(|next_bid| binding_inits.contains_key(next_bid))
                {
                    cur = next_sym;
                    continue;
                }
                break match direct_name {
                    DirectName::Ident(text) => ChainOutcome::Borrowed(text),
                    DirectName::None => fallback_outcome(call_fallback),
                };
            }
            BindingInit::Call {
                func,
                chain,
                direct_name,
            } => {
                if let InitChain::Chain(qual_chain) = chain
                    && let QualMatch::Found(qname) = resolve_qual(qual_chain)
                {
                    break ChainOutcome::Owned(qname);
                }
                if let DirectName::Ident(text) = direct_name {
                    call_fallback = DirectFallback::Ident(text);
                }
                if let SymbolLookup::Found(callee_sym) = occ_symbol(*func)
                    && callee_sym != cur
                {
                    expect = TargetExpectation::TextOnly;
                    cur = callee_sym;
                    continue;
                }
                break fallback_outcome(call_fallback);
            }
        }
    };

    match outcome {
        ChainOutcome::Absent => ResolvedBindingTarget::Absent,
        ChainOutcome::Owned(qname) => ResolvedBindingTarget::Text(qname),
        ChainOutcome::Borrowed(text) => ResolvedBindingTarget::Text(QualifiedText(text.clone())),
        ChainOutcome::StringLiteral(span) => ResolvedBindingTarget::StringLiteral(span),
    }
}
