//! Lazy stable initializer-target resolution for `SyntaxProperty::BindingTarget` in Python.

use super::super::constants::{EMPTY_STR, SEMANTIC_AUX_SOFT_CAP, TARGET_STRING};
use super::super::types::{IdentSlice, ScopedSpan, SymbolIdx};
use super::binding_target_collect;
use super::binding_target_storage::{
    BindingInit, BindingInitTable, BindingStability, BindingTargetBuild, BindingTargetTable,
    CachedInitQual, DirectName, InitChain, InitId, InitLookup, MemoSlot, QualChain,
    ResolvedBindingTarget, SymbolPos, TargetChainNext, TargetEntryHash, TargetTextEntry,
    TargetTextId, VisitEpoch,
};
use super::dismantle::StringAnnotations;
use super::semantic::{OccLookup, PySemantic};
use super::semantic_qual;
use super::semantic_types::{FinalResKind, QualPrefix, QualPrefixKind, SemanticTarget, TailText};
use compact_str::CompactString;
use core::hash::{BuildHasher as _, Hash as _, Hasher as _};
use ruff_python_ast::{Mod, NodeKind as RuffNodeKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxFactBytes;

/// Expected target shape during iterative alias/callee resolution.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetExpectation {
    /// Accept either a symbolic text target or a string literal span.
    Any,
    /// Resolving a call callee: accept only a symbolic text target.
    TextOnly,
}

/// Direct callee identifier retained while chasing call-chain targets (`x = MyType()`).
#[derive(Clone, Copy)]
enum DirectCallee<'a> {
    /// No direct bare callee name recorded.
    None,
    /// Direct identifier name to return if callee resolution yields no deeper symbolic target.
    Ident(IdentSlice<'a>),
}

/// Closed optional `SymbolIdx` returned by symbol lookup helpers.
#[derive(Clone, Copy)]
enum SymbolLookup {
    /// Expression span does not resolve to a lexical symbol.
    Absent,
    /// Resolved lexical symbol index.
    Found(SymbolIdx),
}

/// Zero-allocation result of probing whether an `InitId`'s `QualChain` resolves to a valid import/builtin prefix.
#[derive(Clone, Copy)]
enum QualProbe {
    /// Chain has no import/builtin prefix.
    Absent,
    /// Chain was already interned to `TargetTextId`.
    Cached(TargetTextId),
    /// Chain has a valid `QualPrefix` ready to materialize once the walk exits.
    Prefix(QualPrefix),
}

/// Closed result of interning a [`TargetTextEntry`] into `out_texts`.
#[derive(Clone, Copy)]
enum InternedTarget {
    /// Interned successfully at `TargetTextId`.
    Stored(TargetTextId),
    /// Interner table reached `u32::MAX` capacity.
    Overflow,
}

/// Terminal outcome produced by the zero-allocation alias/call resolution loop before post-loop interning.
#[derive(Clone, Copy)]
enum LoopExit<'a> {
    /// Already resolved to a concrete `ResolvedBindingTarget`.
    Ready(ResolvedBindingTarget),
    /// Terminal bare identifier name requiring post-loop interning.
    DirectName(IdentSlice<'a>),
    /// Terminal qualified chain requiring post-loop tail formatting and interning.
    Qual {
        /// Shared initializer slot index to cache the interned `TargetTextId`.
        init_id: InitId,
        /// Rooted `Name`/`Attribute` chain whose tail should be joined.
        chain: &'a QualChain,
        /// Validated import or builtin prefix handle.
        prefix: QualPrefix,
    },
    /// Terminal fallback to the retained direct callee identifier, if any.
    Callee(DirectCallee<'a>),
    /// Terminal cycle fallback carrying a direct callee name that must not memoize `alias_path`.
    CyclicCallee(IdentSlice<'a>),
}

/// Single step transition emitted while chasing an alias or call initializer.
#[derive(Clone, Copy)]
enum TraceStep<'a> {
    /// Advance to the next lexical symbol in the alias/call chain.
    Continue {
        /// Next symbol table offset to inspect.
        next: SymbolPos,
        /// Target expectation for subsequent hops.
        expect: TargetExpectation,
        /// Retained direct callee identifier, if any.
        direct_callee: DirectCallee<'a>,
    },
    /// Terminate the trace loop with a concrete [`LoopExit`].
    Done(LoopExit<'a>),
}

/// Mutable state shared across iterative symbol-target resolution passes, borrowing pooled scratch.
struct ResolveState<'a> {
    /// Deduplicated RHS initializer pool.
    init_table: &'a BindingInitTable,
    /// Finalized Python semantic tables for qualified-name, symbol, and occurrence resolution.
    semantic: &'a PySemantic,
    /// Reusable zero-clone hash-bucket heads indexing into `out_texts`.
    text_intern_heads: &'a mut FxHashMap<TargetEntryHash, TargetTextId>,
    /// Reusable collision-chain links parallel to `out_texts`.
    text_intern_next: &'a mut Vec<TargetChainNext>,
    /// Reusable output table receiving interned `TargetTextEntry` values in deterministic ID order.
    out_texts: &'a mut Vec<TargetTextEntry>,
    /// Reusable per-`InitId` cached qualified-name resolution.
    init_qual_cache: &'a mut Vec<CachedInitQual>,
    /// Reusable per-symbol memoization slots enabling `O(N)` resolution of arbitrary-length chains.
    memo: &'a mut Vec<MemoSlot>,
    /// Reusable per-symbol active visit epoch for `O(1)` unbounded cycle detection.
    visit_mark: &'a mut Vec<VisitEpoch>,
    /// Monotonic epoch counter incremented per root symbol.
    epoch: VisitEpoch,
    /// Reusable stack of leading pure-alias symbols eligible for path-compression memoization.
    alias_path: &'a mut Vec<SymbolPos>,
}

/// Optional leading identifier prepended before attribute segments in [`ResolveState::join_tail`].
#[derive(Clone, Copy)]
enum TailHead<'a> {
    /// Join attribute segments only (import prefix supplies the module/member root).
    None,
    /// Prepend root builtin identifier before attribute segments.
    Ident(IdentSlice<'a>),
}

impl<'a> ResolveState<'a> {
    /// Classify whether `semantic.symbols[pos]` is never reassigned or deleted after initial binding.
    #[inline]
    fn symbol_stability(&self, pos: SymbolPos) -> BindingStability {
        match self.semantic.symbols.get(pos.0) {
            Some(sym)
                if sym.additional_len.0 == 0
                    && sym.writes.0 == 0
                    && sym.undeleted == Flag::Raised =>
            {
                BindingStability::Stable
            }
            Some(_) | None => BindingStability::Unstable,
        }
    }

    /// Compute the deterministic 64-bit hash bucket key for `entry`.
    #[inline]
    fn hash_entry(entry: &TargetTextEntry) -> TargetEntryHash {
        let mut hasher = FxBuildHasher.build_hasher();
        entry.hash(&mut hasher);
        TargetEntryHash(hasher.finish())
    }

    /// Intern structured `entry` into `self.out_texts` without cloning `entry`.
    fn intern_entry(&mut self, entry: TargetTextEntry) -> InternedTarget {
        let hash = Self::hash_entry(&entry);
        let prev_head = match self.text_intern_heads.get(&hash).copied() {
            Some(head) => {
                let mut cursor = TargetChainNext::Entry(head);
                while let TargetChainNext::Entry(id) = cursor {
                    let Ok(pos) = usize::try_from(id.0) else {
                        break;
                    };
                    if self.out_texts.get(pos) == Some(&entry) {
                        return InternedTarget::Stored(id);
                    }
                    cursor = match self.text_intern_next.get(pos).copied() {
                        Some(next) => next,
                        None => TargetChainNext::End,
                    };
                }
                TargetChainNext::Entry(head)
            }
            None => TargetChainNext::End,
        };
        let Ok(raw) = u32::try_from(self.out_texts.len()) else {
            return InternedTarget::Overflow;
        };
        let id = TargetTextId(raw);
        self.out_texts.push(entry);
        self.text_intern_next.push(prev_head);
        self.text_intern_heads.extend([(hash, id)]);
        InternedTarget::Stored(id)
    }

    /// Join `attrs` (and optional `head` for builtins) into a compact dotted tail without copying any module prefix.
    fn join_tail(head: TailHead<'_>, attrs: &[CompactString]) -> CompactString {
        let head_len = match head {
            TailHead::None => 0_usize,
            TailHead::Ident(first) => first.0.len(),
        };
        let attrs_len: usize = attrs.iter().map(|part| part.len() + 1_usize).sum();
        let mut tail = CompactString::with_capacity(head_len + attrs_len);
        if let TailHead::Ident(first) = head {
            tail.push_str(first.0);
        }
        let has_head = matches!(head, TailHead::Ident(_));
        for (idx, part) in attrs.iter().enumerate() {
            if has_head || idx > 0_usize {
                tail.push('.');
            }
            tail.push_str(part.as_str());
        }
        tail
    }

    /// Probe whether `init_id`'s `QualChain` has a valid import/builtin prefix without allocating.
    fn probe_init_qual(&mut self, init_id: InitId, chain: &QualChain) -> QualProbe {
        let Ok(pos) = usize::try_from(init_id.0) else {
            return QualProbe::Absent;
        };
        match self.init_qual_cache.get(pos).copied() {
            Some(CachedInitQual::Text(id)) => return QualProbe::Cached(id),
            Some(CachedInitQual::Absent) => return QualProbe::Absent,
            Some(CachedInitQual::Unchecked) | None => {}
        }
        let head_key = SemanticTarget {
            span: chain.head,
            kind: RuffNodeKind::ExprName,
        };
        match self.semantic.occurrences.get(&head_key) {
            Some(&occ)
                if semantic_qual::has_valid_prefix(
                    occ.qual_prefix,
                    &self.semantic.module_prefixes,
                    &self.semantic.import_prefixes,
                ) == Flag::Raised =>
            {
                QualProbe::Prefix(occ.qual_prefix)
            }
            Some(_) | None => {
                if let Some(slot) = self.init_qual_cache.get_mut(pos) {
                    *slot = CachedInitQual::Absent;
                }
                QualProbe::Absent
            }
        }
    }

    /// Look up the lexical `SymbolIdx` resolved at `span`.
    fn occ_symbol(&self, span: ScopedSpan) -> SymbolLookup {
        let key = SemanticTarget {
            span,
            kind: RuffNodeKind::ExprName,
        };
        match self.semantic.occurrences.get(&key) {
            Some(occ) if occ.res_kind == FinalResKind::Symbol => SymbolLookup::Found(occ.symbol),
            Some(_) | None => SymbolLookup::Absent,
        }
    }

    /// Advance the cycle-detection epoch and clear the reusable alias path buffer.
    fn begin_trace(&mut self) -> VisitEpoch {
        self.epoch = VisitEpoch(self.epoch.0.wrapping_add(1_u32));
        if self.epoch == VisitEpoch::ZERO {
            self.visit_mark.fill(VisitEpoch::ZERO);
            self.epoch = VisitEpoch::ONE;
        }
        self.alias_path.clear();
        if self.alias_path.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.alias_path.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }
        self.epoch
    }

    /// Resolve a cached [`MemoSlot`] into a [`LoopExit`] respecting `expect`.
    fn cached_exit(
        cached: ResolvedBindingTarget,
        expect: TargetExpectation,
        direct_callee: DirectCallee<'a>,
    ) -> LoopExit<'a> {
        match cached {
            ResolvedBindingTarget::Text(id) => LoopExit::Ready(ResolvedBindingTarget::Text(id)),
            ResolvedBindingTarget::StringLiteral(span) if expect != TargetExpectation::TextOnly => {
                LoopExit::Ready(ResolvedBindingTarget::StringLiteral(span))
            }
            ResolvedBindingTarget::StringLiteral(_) | ResolvedBindingTarget::Absent => {
                LoopExit::Callee(direct_callee)
            }
        }
    }

    /// Advance one alias or call hop after qualified-prefix probing yields no immediate prefix.
    fn step_init(
        &self,
        cur: SymbolPos,
        init: &'a BindingInit,
        expect: TargetExpectation,
        direct_callee: DirectCallee<'a>,
    ) -> TraceStep<'a> {
        match init {
            BindingInit::Alias {
                rhs, direct_name, ..
            } => {
                if let SymbolLookup::Found(next_sym) = self.occ_symbol(*rhs)
                    && let Ok(next_idx) = usize::try_from(next_sym.0)
                    && next_idx != cur.0
                    && self.symbol_stability(SymbolPos(next_idx)) == BindingStability::Stable
                    && self
                        .semantic
                        .symbols
                        .get(next_idx)
                        .is_some_and(|next_info| {
                            self.init_table
                                .by_binding
                                .contains_key(&next_info.primary_bid)
                        })
                {
                    return TraceStep::Continue {
                        next: SymbolPos(next_idx),
                        expect,
                        direct_callee,
                    };
                }
                TraceStep::Done(match direct_name {
                    DirectName::Ident(text) => LoopExit::DirectName(IdentSlice(text.as_str())),
                    DirectName::None => LoopExit::Callee(direct_callee),
                })
            }
            BindingInit::Call {
                func, direct_name, ..
            } => {
                let next_callee = match direct_name {
                    DirectName::Ident(text) => DirectCallee::Ident(IdentSlice(text.as_str())),
                    DirectName::None => direct_callee,
                };
                if let SymbolLookup::Found(callee_sym) = self.occ_symbol(*func)
                    && let Ok(next_idx) = usize::try_from(callee_sym.0)
                    && next_idx != cur.0
                {
                    return TraceStep::Continue {
                        next: SymbolPos(next_idx),
                        expect: TargetExpectation::TextOnly,
                        direct_callee: next_callee,
                    };
                }
                TraceStep::Done(LoopExit::Callee(next_callee))
            }
            BindingInit::StringLiteral(_) => TraceStep::Done(LoopExit::Callee(direct_callee)),
        }
    }

    /// Trace unreassigned alias and call chains iteratively from `start` without allocating.
    fn trace_symbol(&mut self, start: SymbolPos) -> LoopExit<'a> {
        if let Some(MemoSlot::Done(cached)) = self.memo.get(start.0).copied() {
            return LoopExit::Ready(cached);
        }
        let epoch = self.begin_trace();
        let (mut cur, mut expect) = (start, TargetExpectation::Any);
        let (mut direct_callee, mut recording_pure_aliases) = (DirectCallee::None, Flag::Raised);

        loop {
            if let Some(MemoSlot::Done(cached)) = self.memo.get(cur.0).copied() {
                break Self::cached_exit(cached, expect, direct_callee);
            }
            if self.symbol_stability(cur) != BindingStability::Stable {
                break LoopExit::Callee(direct_callee);
            }
            let Some(mark) = self.visit_mark.get_mut(cur.0) else {
                break LoopExit::Callee(direct_callee);
            };
            if *mark == epoch {
                break match direct_callee {
                    DirectCallee::Ident(text) => LoopExit::CyclicCallee(text),
                    DirectCallee::None => LoopExit::Callee(DirectCallee::None),
                };
            }
            *mark = epoch;
            let Some(sym) = self.semantic.symbols.get(cur.0) else {
                break LoopExit::Callee(direct_callee);
            };
            let InitLookup::Found(init_id, init) = self.init_table.get_by_binding(sym.primary_bid)
            else {
                break LoopExit::Callee(direct_callee);
            };
            if let BindingInit::StringLiteral(span) = init {
                break if expect == TargetExpectation::TextOnly {
                    LoopExit::Callee(direct_callee)
                } else {
                    LoopExit::Ready(ResolvedBindingTarget::StringLiteral(*span))
                };
            }
            let (BindingInit::Alias { chain, .. } | BindingInit::Call { chain, .. }) = init else {
                break LoopExit::Callee(direct_callee);
            };
            if matches!(init, BindingInit::Alias { .. }) && recording_pure_aliases == Flag::Raised {
                self.alias_path.push(cur);
            }
            if matches!(init, BindingInit::Call { .. }) {
                recording_pure_aliases = Flag::Lowered;
            }
            if let InitChain::Chain(qual_chain) = chain {
                match self.probe_init_qual(init_id, qual_chain) {
                    QualProbe::Cached(id) => {
                        break LoopExit::Ready(ResolvedBindingTarget::Text(id));
                    }
                    QualProbe::Prefix(prefix) => {
                        break LoopExit::Qual {
                            init_id,
                            chain: qual_chain,
                            prefix,
                        };
                    }
                    QualProbe::Absent => {}
                }
            }
            match self.step_init(cur, init, expect, direct_callee) {
                TraceStep::Continue {
                    next,
                    expect: next_expect,
                    direct_callee: next_callee,
                } => {
                    cur = next;
                    expect = next_expect;
                    direct_callee = next_callee;
                }
                TraceStep::Done(exit) => break exit,
            }
        }
    }

    /// Materialize and memoize the terminal [`LoopExit`] for `start` and its pure-alias prefix.
    fn finish_symbol(&mut self, start: SymbolPos, exit: LoopExit<'a>) -> ResolvedBindingTarget {
        let memoize_alias_path = !matches!(exit, LoopExit::CyclicCallee(_));
        let outcome = match exit {
            LoopExit::Ready(target) => target,
            LoopExit::DirectName(text)
            | LoopExit::Callee(DirectCallee::Ident(text))
            | LoopExit::CyclicCallee(text) => match self.intern_entry(TargetTextEntry {
                prefix: QualPrefix::NONE,
                tail: CompactString::from(text.0),
            }) {
                InternedTarget::Stored(id) => ResolvedBindingTarget::Text(id),
                InternedTarget::Overflow => ResolvedBindingTarget::Absent,
            },
            LoopExit::Callee(DirectCallee::None) => ResolvedBindingTarget::Absent,
            LoopExit::Qual {
                init_id,
                chain,
                prefix,
            } => {
                let tail = match prefix.decode() {
                    QualPrefixKind::Builtin => Self::join_tail(
                        TailHead::Ident(IdentSlice(chain.head_name.as_str())),
                        &chain.attrs,
                    ),
                    QualPrefixKind::Import(_) => Self::join_tail(TailHead::None, &chain.attrs),
                    QualPrefixKind::None => CompactString::const_new(EMPTY_STR),
                };
                match self.intern_entry(TargetTextEntry { prefix, tail }) {
                    InternedTarget::Stored(id) => {
                        if let Ok(pos) = usize::try_from(init_id.0)
                            && let Some(slot) = self.init_qual_cache.get_mut(pos)
                        {
                            *slot = CachedInitQual::Text(id);
                        }
                        ResolvedBindingTarget::Text(id)
                    }
                    InternedTarget::Overflow => ResolvedBindingTarget::Absent,
                }
            }
        };

        if let Some(slot) = self.memo.get_mut(start.0) {
            *slot = MemoSlot::Done(outcome);
        }
        if memoize_alias_path {
            for &path_pos in &*self.alias_path {
                if let Some(slot) = self.memo.get_mut(path_pos.0) {
                    *slot = MemoSlot::Done(outcome);
                }
            }
        }
        outcome
    }
}

/// Lazily populate reusable [`BindingTargetTable`] in place for every finalized symbol.
pub(in super::super) fn build_lazy_targets_into(
    module: &Mod,
    annotations: &StringAnnotations,
    semantic: &PySemantic,
    build: BindingTargetBuild<'_>,
) {
    let BindingTargetBuild { scratch, targets } = build;
    targets.reset_bounded();
    binding_target_collect::collect_all_inits_into(module, annotations, semantic, scratch);
    let count = semantic.symbols.len();
    scratch.reset_resolve_buffers();
    scratch
        .init_qual_cache
        .resize(scratch.init_table.inits.len(), CachedInitQual::Unchecked);
    scratch.memo.resize(count, MemoSlot::Pending);
    scratch.visit_mark.resize(count, VisitEpoch::ZERO);

    let mut state = ResolveState {
        init_table: &scratch.init_table,
        semantic,
        text_intern_heads: &mut scratch.text_intern_heads,
        text_intern_next: &mut scratch.text_intern_next,
        out_texts: &mut targets.texts,
        init_qual_cache: &mut scratch.init_qual_cache,
        memo: &mut scratch.memo,
        visit_mark: &mut scratch.visit_mark,
        epoch: VisitEpoch::ZERO,
        alias_path: &mut scratch.alias_path,
    };
    targets.per_symbol.reserve(count);
    for idx in 0..count {
        let pos = SymbolPos(idx);
        let exit = state.trace_symbol(pos);
        targets.per_symbol.push(state.finish_symbol(pos, exit));
    }
    scratch.reset_bounded();
}

/// Convert a finalized [`ResolvedBindingTarget`] directly into inline-capable `SyntaxFactBytes`.
pub(super) fn resolved_target_to_fact_bytes(
    target: ResolvedBindingTarget,
    targets: &BindingTargetTable,
    sem: &PySemantic,
) -> Result<SyntaxFactBytes<'static>, WalkError> {
    let ResolvedBindingTarget::Text(id) = target else {
        return Ok(SyntaxFactBytes::Absent);
    };
    let Ok(pos) = usize::try_from(id.0) else {
        return Err(WalkError::Library);
    };
    let Some(entry) = targets.texts.get(pos) else {
        return Err(WalkError::Library);
    };
    Ok(SyntaxFactBytes::Text(
        semantic_qual::format_prefix_tail_text(
            entry.prefix,
            TailText(entry.tail.as_str()),
            &sem.module_prefixes,
            &sem.import_prefixes,
        )?,
    ))
}

/// Convert a finalized [`ResolvedBindingTarget`] into an owned Ryo `SyntaxValue` on demand.
pub(super) fn resolved_target_to_syntax_value(
    target: ResolvedBindingTarget,
    targets: &BindingTargetTable,
    sem: &PySemantic,
) -> Result<SyntaxValue, WalkError> {
    match target {
        ResolvedBindingTarget::Absent => Ok(SyntaxValue::Absent),
        ResolvedBindingTarget::Text(id) => {
            let Ok(pos) = usize::try_from(id.0) else {
                return Err(WalkError::Library);
            };
            let Some(entry) = targets.texts.get(pos) else {
                return Err(WalkError::Library);
            };
            semantic_qual::format_prefix_tail_value(
                entry.prefix,
                TailText(entry.tail.as_str()),
                &sem.module_prefixes,
                &sem.import_prefixes,
            )
        }
        ResolvedBindingTarget::StringLiteral(span) => {
            Ok(SyntaxValue::Items(Box::new([SyntaxItem {
                span,
                key: SyntaxItemKey::Text(TARGET_STRING.into()),
            }])))
        }
    }
}

/// Resolve `SyntaxProperty::BindingTarget` for a pre-looked-up occurrence directly into `SyntaxFactBytes`.
pub(in super::super) fn binding_target_fact_bytes_for_occ(
    sem: &PySemantic,
    occ: OccLookup,
    targets: &BindingTargetTable,
) -> Result<SyntaxFactBytes<'static>, WalkError> {
    let OccLookup::Found(occ) = occ else {
        return Ok(SyntaxFactBytes::Absent);
    };
    if occ.res_kind != FinalResKind::Symbol {
        return Ok(SyntaxFactBytes::Absent);
    }
    let Ok(sym_pos) = usize::try_from(occ.symbol.0) else {
        return Err(WalkError::Library);
    };
    let Some(&target) = targets.per_symbol.get(sym_pos) else {
        return Err(WalkError::Library);
    };
    resolved_target_to_fact_bytes(target, targets, sem)
}

/// Answer `SyntaxProperty::BindingTarget` for a pre-looked-up occurrence.
pub(in super::super) fn query_binding_target_for_occ(
    sem: &PySemantic,
    occ: OccLookup,
    targets: &BindingTargetTable,
) -> Result<SyntaxValue, WalkError> {
    let OccLookup::Found(occ) = occ else {
        return Ok(SyntaxValue::Absent);
    };
    if occ.res_kind != FinalResKind::Symbol {
        return Ok(SyntaxValue::Absent);
    }
    let Ok(sym_pos) = usize::try_from(occ.symbol.0) else {
        return Err(WalkError::Library);
    };
    let Some(&target) = targets.per_symbol.get(sym_pos) else {
        return Err(WalkError::Library);
    };
    resolved_target_to_syntax_value(target, targets, sem)
}
