//! Lazy stable initializer-target resolution for `SyntaxProperty::BindingTarget` in Python.

mod collect;
mod storage;

use self::storage::{
    BindingInit, BindingInitTable, BindingStability, CachedInitQual, DirectName, InitChain, InitId,
    InitLookup, MemoSlot, QualChain,
};
pub(in super::super) use self::storage::{BindingTargetScratch, BindingTargetTable};
pub(super) use self::storage::{ResolvedBindingTarget, TargetTextEntry, TargetTextId};
use super::super::constants::{SEMANTIC_AUX_SOFT_CAP, TARGET_STRING};
use super::super::types::{ScopedSpan, StringAnnotations, SymbolIdx};
use super::semantic::{FinalResKind, PySemantic};
use super::semantic_qual;
use super::semantic_types::{ImportPrefixEntry, QualPrefix, QualPrefixKind, SemanticTarget};
use compact_str::CompactString;
use ruff_python_ast::{Mod, NodeKind as RuffNodeKind};
use rustc_hash::FxHashMap;
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};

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
    Ident(&'a str),
}

/// Closed optional `SymbolIdx` returned by symbol lookup callbacks.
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

/// Terminal outcome produced by the zero-allocation alias/call resolution loop before post-loop interning.
#[derive(Clone, Copy)]
enum LoopExit<'a> {
    /// Already resolved to a concrete `ResolvedBindingTarget`.
    Ready(ResolvedBindingTarget),
    /// Terminal bare identifier name requiring post-loop interning.
    DirectName(&'a str),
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
    CyclicCallee(&'a str),
}

/// Mutable state shared across iterative symbol-target resolution passes, borrowing pooled scratch.
struct ResolveState<'a> {
    /// Deduplicated RHS initializer pool.
    init_table: &'a BindingInitTable,
    /// Finalized Python semantic tables for qualified-name, symbol, and occurrence resolution.
    semantic: &'a PySemantic,
    /// Reusable interner map from `TargetTextEntry` to `TargetTextId`.
    text_intern: &'a mut FxHashMap<TargetTextEntry, TargetTextId>,
    /// Reusable output table receiving interned `TargetTextEntry` values in deterministic ID order.
    out_texts: &'a mut Vec<TargetTextEntry>,
    /// Reusable per-`InitId` cached qualified-name resolution.
    init_qual_cache: &'a mut Vec<CachedInitQual>,
    /// Reusable per-symbol memoization slots enabling `O(N)` resolution of arbitrary-length chains.
    memo: &'a mut Vec<MemoSlot>,
    /// Reusable per-symbol active visit epoch for `O(1)` unbounded cycle detection.
    visit_mark: &'a mut Vec<u32>,
    /// Monotonic epoch counter incremented per root symbol.
    epoch: u32,
    /// Reusable stack of leading pure-alias symbols eligible for path-compression memoization.
    alias_path: &'a mut Vec<usize>,
}

/// Optional leading identifier prepended before attribute segments in [`ResolveState::join_tail`].
#[derive(Clone, Copy)]
enum TailHead<'a> {
    /// Join attribute segments only (import prefix supplies the module/member root).
    None,
    /// Prepend root builtin identifier before attribute segments.
    Ident(&'a str),
}

impl<'a> ResolveState<'a> {
    /// Classify whether `semantic.symbols[idx]` is never reassigned or deleted after initial binding.
    #[inline]
    fn symbol_stability(&self, idx: usize) -> BindingStability {
        match self.semantic.symbols.get(idx) {
            Some(sym)
                if sym.additional_len == 0
                    && sym.writes.0 == 0
                    && sym.undeleted == Flag::Raised =>
            {
                BindingStability::Stable
            }
            Some(_) | None => BindingStability::Unstable,
        }
    }

    /// Intern structured `entry` into `self.text_intern` and `self.out_texts`, returning its shared `TargetTextId`.
    fn intern_entry(&mut self, entry: TargetTextEntry) -> TargetTextId {
        if let Some(&id) = self.text_intern.get(&entry) {
            return id;
        }
        let id = TargetTextId(u32::try_from(self.out_texts.len()).unwrap_or(u32::MAX));
        self.out_texts.push(entry.clone());
        self.text_intern.extend([(entry, id)]);
        id
    }

    /// Whether `rhs` resolves to another stable symbol that carries its own tracked initializer.
    fn next_alias_symbol(&self, rhs: ScopedSpan, cur_idx: usize) -> SymbolLookup {
        if let SymbolLookup::Found(next_sym) = self.occ_symbol(rhs)
            && let Ok(next_idx) = usize::try_from(next_sym.0)
            && next_idx != cur_idx
            && self.symbol_stability(next_idx) == BindingStability::Stable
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
            SymbolLookup::Found(next_sym)
        } else {
            SymbolLookup::Absent
        }
    }

    /// Join `attrs` (and optional `head` for builtins) into a compact dotted tail without copying any module prefix.
    fn join_tail(head: TailHead<'_>, attrs: &[CompactString]) -> CompactString {
        let head_len = match head {
            TailHead::None => 0_usize,
            TailHead::Ident(first) => first.len(),
        };
        let attrs_len: usize = attrs.iter().map(|part| part.len() + 1_usize).sum();
        let mut tail = CompactString::with_capacity(head_len + attrs_len);
        if let TailHead::Ident(first) = head {
            tail.push_str(first);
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
        let pos = usize::try_from(init_id.0).unwrap_or(usize::MAX);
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
            Some(occ) if occ.res_kind == FinalResKind::Symbol => {
                SymbolLookup::Found(SymbolIdx(occ.symbol))
            }
            Some(_) | None => SymbolLookup::Absent,
        }
    }

    /// Advance the cycle-detection epoch and clear the reusable alias path buffer.
    fn begin_trace(&mut self) -> u32 {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.visit_mark.fill(0);
            self.epoch = 1;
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

    /// Trace unreassigned alias and call chains iteratively from `start_idx` without allocating.
    fn trace_symbol(&mut self, start_idx: usize) -> LoopExit<'a> {
        if let Some(MemoSlot::Done(cached)) = self.memo.get(start_idx).copied() {
            return LoopExit::Ready(cached);
        }
        let epoch = self.begin_trace();
        let (mut cur_idx, mut expect) = (start_idx, TargetExpectation::Any);
        let (mut direct_callee, mut recording_pure_aliases) = (DirectCallee::None, Flag::Raised);

        loop {
            if let Some(MemoSlot::Done(cached)) = self.memo.get(cur_idx).copied() {
                break Self::cached_exit(cached, expect, direct_callee);
            }
            if self.symbol_stability(cur_idx) != BindingStability::Stable {
                break LoopExit::Callee(direct_callee);
            }
            let Some(mark) = self.visit_mark.get_mut(cur_idx) else {
                break LoopExit::Callee(direct_callee);
            };
            if *mark == epoch {
                break match direct_callee {
                    DirectCallee::Ident(text) => LoopExit::CyclicCallee(text),
                    DirectCallee::None => LoopExit::Callee(DirectCallee::None),
                };
            }
            *mark = epoch;
            let Some(sym) = self.semantic.symbols.get(cur_idx) else {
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
                self.alias_path.push(cur_idx);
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
            match init {
                BindingInit::Alias {
                    rhs, direct_name, ..
                } => {
                    if let SymbolLookup::Found(next_sym) = self.next_alias_symbol(*rhs, cur_idx)
                        && let Ok(next_idx) = usize::try_from(next_sym.0)
                    {
                        cur_idx = next_idx;
                        continue;
                    }
                    break match direct_name {
                        DirectName::Ident(text) => LoopExit::DirectName(text.as_str()),
                        DirectName::None => LoopExit::Callee(direct_callee),
                    };
                }
                BindingInit::Call {
                    func, direct_name, ..
                } => {
                    if let DirectName::Ident(text) = direct_name {
                        direct_callee = DirectCallee::Ident(text.as_str());
                    }
                    if let SymbolLookup::Found(callee_sym) = self.occ_symbol(*func)
                        && let Ok(next_idx) = usize::try_from(callee_sym.0)
                        && next_idx != cur_idx
                    {
                        expect = TargetExpectation::TextOnly;
                        cur_idx = next_idx;
                        continue;
                    }
                    break LoopExit::Callee(direct_callee);
                }
                BindingInit::StringLiteral(_) => break LoopExit::Callee(direct_callee),
            }
        }
    }

    /// Materialize and memoize the terminal [`LoopExit`] for `start_idx` and its pure-alias prefix.
    fn finish_symbol(&mut self, start_idx: usize, exit: LoopExit<'a>) -> ResolvedBindingTarget {
        let memoize_alias_path = !matches!(exit, LoopExit::CyclicCallee(_));
        let outcome = match exit {
            LoopExit::Ready(target) => target,
            LoopExit::DirectName(text)
            | LoopExit::Callee(DirectCallee::Ident(text))
            | LoopExit::CyclicCallee(text) => {
                ResolvedBindingTarget::Text(self.intern_entry(TargetTextEntry {
                    prefix: QualPrefix::NONE,
                    tail: CompactString::from(text),
                }))
            }
            LoopExit::Callee(DirectCallee::None) => ResolvedBindingTarget::Absent,
            LoopExit::Qual {
                init_id,
                chain,
                prefix,
            } => {
                let tail = match prefix.decode() {
                    QualPrefixKind::Builtin => {
                        Self::join_tail(TailHead::Ident(chain.head_name.as_str()), &chain.attrs)
                    }
                    QualPrefixKind::Import(_) => Self::join_tail(TailHead::None, &chain.attrs),
                    QualPrefixKind::None => CompactString::const_new(""),
                };
                let id = self.intern_entry(TargetTextEntry { prefix, tail });
                let pos = usize::try_from(init_id.0).unwrap_or(usize::MAX);
                if let Some(slot) = self.init_qual_cache.get_mut(pos) {
                    *slot = CachedInitQual::Text(id);
                }
                ResolvedBindingTarget::Text(id)
            }
        };

        if let Some(slot) = self.memo.get_mut(start_idx) {
            *slot = MemoSlot::Done(outcome);
        }
        if memoize_alias_path {
            for &path_idx in self.alias_path.iter() {
                if let Some(slot) = self.memo.get_mut(path_idx) {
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
    scratch: &mut BindingTargetScratch,
    out: &mut BindingTargetTable,
) {
    out.texts.clear();
    out.per_symbol.clear();
    collect::collect_all_inits_into(
        module,
        annotations,
        semantic,
        &mut scratch.init_table,
        &mut scratch.binding_links,
        &mut scratch.attr_scratch,
        &mut scratch.slot_inits,
    );
    let count = semantic.symbols.len();
    scratch.text_intern.clear();
    scratch.init_qual_cache.clear();
    scratch
        .init_qual_cache
        .resize(scratch.init_table.inits.len(), CachedInitQual::Unchecked);
    scratch.memo.clear();
    scratch.memo.resize(count, MemoSlot::Pending);
    scratch.visit_mark.clear();
    scratch.visit_mark.resize(count, 0_u32);
    scratch.alias_path.clear();

    let mut state = ResolveState {
        init_table: &scratch.init_table,
        semantic,
        text_intern: &mut scratch.text_intern,
        out_texts: &mut out.texts,
        init_qual_cache: &mut scratch.init_qual_cache,
        memo: &mut scratch.memo,
        visit_mark: &mut scratch.visit_mark,
        epoch: 0,
        alias_path: &mut scratch.alias_path,
    };
    out.per_symbol.reserve(count);
    for idx in 0..count {
        let exit = state.trace_symbol(idx);
        out.per_symbol.push(state.finish_symbol(idx, exit));
    }
    scratch.reset_bounded();
}

/// Render a finalized `ResolvedBindingTarget` text into caller-owned `out` bytes on demand.
pub(super) fn render_target_into(
    target: ResolvedBindingTarget,
    texts: &[TargetTextEntry],
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
    out: &mut Vec<u8>,
) -> Result<Flag, WalkError> {
    let ResolvedBindingTarget::Text(id) = target else {
        return Ok(Flag::Lowered);
    };
    let Some(entry) = usize::try_from(id.0).ok().and_then(|pos| texts.get(pos)) else {
        return Err(WalkError::Library);
    };
    semantic_qual::render_prefix_tail_into(
        entry.prefix,
        entry.tail.as_str(),
        module_prefixes,
        import_prefixes,
        out,
    )
}

/// Convert a finalized `ResolvedBindingTarget` into an owned Ryo `SyntaxValue` on demand.
pub(super) fn to_syntax_value(
    target: ResolvedBindingTarget,
    texts: &[TargetTextEntry],
    module_prefixes: &[Box<str>],
    import_prefixes: &[ImportPrefixEntry],
) -> Result<SyntaxValue, WalkError> {
    match target {
        ResolvedBindingTarget::Absent => Ok(SyntaxValue::Absent),
        ResolvedBindingTarget::Text(id) => {
            let Some(entry) = usize::try_from(id.0).ok().and_then(|pos| texts.get(pos)) else {
                return Err(WalkError::Library);
            };
            semantic_qual::format_prefix_tail_value(
                entry.prefix,
                entry.tail.as_str(),
                module_prefixes,
                import_prefixes,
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
