//! Lazy stable initializer-target resolution for `SyntaxProperty::BindingTarget` in Python.

mod collect;

use super::super::constants::TARGET_STRING;
use super::super::types::{
    AnnotationIdx, AnnotationOrigin, QualifiedText, ScopedSpan, StringAnnotations, SymbolIdx,
};
use super::semantic::{FinalResKind, PySemantic};
use super::semantic_qual;
use super::semantic_types::{BindingIdx, QualMatch, QualPrefix, SemanticTarget};
use compact_str::CompactString;
use ruff_python_ast::{Mod, NodeKind as RuffNodeKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::{ByteSpan, Flag};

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
enum SymbolLookup {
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
pub(in super::super) enum ResolvedBindingTarget {
    /// Symbol is reassigned, deleted, or initialized from a non-target expression.
    Absent,
    /// Stable qualified/symbolic target name (e.g. `typing.NewType`, `builtins.dict`, `os.path.join`).
    Text(QualifiedText),
    /// Stable string literal initializer span.
    StringLiteral(ByteSpan),
}

/// Outcome of inspecting an assignment RHS for `BindingInit` capture.
pub(super) enum InitCapture {
    /// RHS does not represent a trackable target initializer.
    None,
    /// RHS captured as `BindingInit`.
    Captured(BindingInit),
}

/// Lazily build `ResolvedBindingTarget` for every finalized symbol on first `BindingTarget` query.
pub(in super::super) fn build_lazy_targets(
    module: &Mod,
    annotations: &StringAnnotations,
    semantic: &PySemantic,
) -> Vec<ResolvedBindingTarget> {
    let mut binding_inits: FxHashMap<BindingIdx, BindingInit> =
        FxHashMap::with_hasher(FxBuildHasher);
    match module {
        Mod::Module(mod_body) => {
            collect::collect_stmt_inits(&mod_body.body, semantic, &mut binding_inits);
        }
        Mod::Expression(expr_mod) => {
            let mut expr_stack = Vec::new();
            collect::collect_expr_inits(
                AnnotationOrigin::Main,
                &expr_mod.body,
                semantic,
                &mut expr_stack,
                &mut binding_inits,
            );
        }
    }
    let mut expr_stack = Vec::new();
    for (idx, entry) in annotations.entries.iter().enumerate() {
        collect::collect_expr_inits(
            AnnotationOrigin::SubAst(AnnotationIdx(idx)),
            entry.parsed.expr(),
            semantic,
            &mut expr_stack,
            &mut binding_inits,
        );
    }
    let primary_bids: Vec<BindingIdx> =
        semantic.symbols.iter().map(|sym| sym.primary_bid).collect();
    let stability: Vec<BindingStability> = semantic
        .symbols
        .iter()
        .map(|sym| {
            if sym.additional_len == 0 && sym.writes.0 == 0 && sym.undeleted == Flag::Raised {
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
        let Some(&occ) = semantic.occurrences.get(&head_key) else {
            return QualMatch::Absent;
        };
        if occ.qual_prefix == QualPrefix::NONE {
            return QualMatch::Absent;
        }
        let attr_refs: Vec<&str> = chain.attrs.iter().map(CompactString::as_str).collect();
        semantic_qual::format_chain_with_prefix(
            occ.qual_prefix,
            chain.head_name.as_str(),
            &attr_refs,
            &semantic.import_prefixes,
        )
    };
    let occ_symbol = |span: ScopedSpan| -> SymbolLookup {
        let key = SemanticTarget {
            span,
            kind: RuffNodeKind::ExprName,
        };
        match semantic.occurrences.get(&key) {
            Some(occ) if occ.res_kind == FinalResKind::Symbol => {
                SymbolLookup::Found(SymbolIdx(occ.symbol))
            }
            Some(_) | None => SymbolLookup::Absent,
        }
    };
    let count = primary_bids.len();
    let mut resolved = Vec::with_capacity(count);
    for idx in 0..count {
        let sym = SymbolIdx(u32::try_from(idx).unwrap_or(u32::MAX));
        resolved.push(resolve_symbol_target(
            sym,
            &primary_bids,
            &stability,
            &binding_inits,
            &resolve_qual,
            &occ_symbol,
        ));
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
    let mut seen = [SymbolIdx(u32::MAX); MAX_TARGET_HOPS];
    let mut seen_len = 0_usize;
    let mut cur = start_sym;
    let mut expect = TargetExpectation::Any;
    let mut call_fallback = DirectFallback::None;

    let outcome = loop {
        let cur_idx = usize::try_from(cur.0).unwrap_or(usize::MAX);
        if stability.get(cur_idx).copied() != Some(BindingStability::Stable) {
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

        let Some(&bid) = primary_bids.get(cur_idx) else {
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
                {
                    let next_idx = usize::try_from(next_sym.0).unwrap_or(usize::MAX);
                    if stability.get(next_idx).copied() == Some(BindingStability::Stable)
                        && primary_bids
                            .get(next_idx)
                            .is_some_and(|next_bid| binding_inits.contains_key(next_bid))
                    {
                        cur = next_sym;
                        continue;
                    }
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
