//! Lazy stable initializer-target resolution for `SyntaxProperty::BindingTarget` in Python.

mod collect;

use super::super::constants::{SEMANTIC_AUX_SOFT_CAP, TARGET_STRING};
use super::super::types::{
    AnnotationIdx, AnnotationOrigin, ScopedSpan, StringAnnotations, SymbolIdx,
};
use super::semantic::{FinalResKind, PySemantic};
use super::semantic_qual;
use super::semantic_types::{
    BindingIdx, ImportPrefixEntry, QualPrefix, QualPrefixKind, SemanticTarget,
};
use compact_str::CompactString;
use ruff_python_ast::{Mod, NodeKind as RuffNodeKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::{ByteSpan, Flag};

/// Typed index into [`BindingInitTable::inits`] shared across chained assignment targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct InitId(pub(super) u32);

/// Typed index into [`BindingTargetTable::texts`] deduplicating resolved target strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct TargetTextId(pub(super) u32);

/// Whether a lexical symbol is never reassigned or deleted after its initial binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BindingStability {
    /// Symbol has additional writes, deletions, or rebindings.
    Unstable,
    /// Symbol is bound once and never modified or deleted.
    Stable,
}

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
    Ident(&'a CompactString),
}

/// Memoization slot for iterative `O(N)` alias-chain resolution across all symbols.
#[derive(Clone, Copy, Debug)]
enum MemoSlot {
    /// Symbol has not yet been finalized.
    Pending,
    /// Symbol resolved to a final [`ResolvedBindingTarget`].
    Done(ResolvedBindingTarget),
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

/// Shared pool of captured `BindingInit` descriptors so chained assignments (`a = b = ... = rhs`) retain `O(K + L)` bytes.
#[derive(Debug)]
pub(super) struct BindingInitTable {
    /// Deduplicated RHS initializer descriptors referenced by [`InitId`].
    pub(super) inits: Vec<BindingInit>,
    /// Mapping from concrete `BindingIdx` to its shared [`InitId`].
    pub(super) by_binding: FxHashMap<BindingIdx, InitId>,
}

impl BindingInitTable {
    /// Construct an empty `BindingInitTable`.
    fn new() -> Self {
        Self {
            inits: Vec::new(),
            by_binding: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Push one `BindingInit` into the shared pool and return its `InitId`.
    pub(super) fn push_init(&mut self, init: BindingInit) -> InitId {
        let id = InitId(u32::try_from(self.inits.len()).unwrap_or(u32::MAX));
        self.inits.push(init);
        id
    }

    /// Look up the shared `(InitId, &BindingInit)` attached to `bid`.
    fn get_by_binding(&self, bid: BindingIdx) -> InitLookup<'_> {
        let Some(&init_id) = self.by_binding.get(&bid) else {
            return InitLookup::Absent;
        };
        let Some(init) = usize::try_from(init_id.0)
            .ok()
            .and_then(|pos| self.inits.get(pos))
        else {
            return InitLookup::Absent;
        };
        InitLookup::Found(init_id, init)
    }
}

/// Closed outcome of looking up a `BindingIdx` in [`BindingInitTable`].
enum InitLookup<'a> {
    /// No trackable initializer recorded for this binding.
    Absent,
    /// Shared pool index and borrowed `BindingInit`.
    Found(InitId, &'a BindingInit),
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

/// Structured `O(1)`-prefix binding target text entry sharing `PySemantic`'s deduplicated module prefixes.
///
/// Stores ONLY the 4-byte `QualPrefix` handle plus the short trailing attribute suffix `tail`,
/// guaranteeing `O(K + L)` retained memory even for `K` distinct suffixes on a length-`L` module.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct TargetTextEntry {
    /// Shared import/builtin prefix handle (`QualPrefix::NONE` for un-prefixed bare identifiers).
    pub(super) prefix: QualPrefix,
    /// Trailing dotted suffix (`attrs` for `Import`, `head[.attrs]` for `Builtin`, bare name for `NONE`).
    pub(super) tail: CompactString,
}

/// Compact finalized stable target computed for an unreassigned Python lexical symbol.
#[derive(Clone, Copy, Debug)]
pub(super) enum ResolvedBindingTarget {
    /// Symbol is reassigned, deleted, or initialized from a non-target expression.
    Absent,
    /// Stable qualified/symbolic target name interned once in [`BindingTargetTable::texts`].
    Text(TargetTextId),
    /// Stable string literal initializer span.
    StringLiteral(ByteSpan),
}

/// Lazily built `BindingTarget` lookup table with structured `O(K + L)` prefix-shared target entries.
#[derive(Debug)]
pub(in super::super) struct BindingTargetTable {
    /// Deduplicated structured `(QualPrefix, tail)` target entries shared across aliases and assignments.
    pub(super) texts: Vec<TargetTextEntry>,
    /// Compact per-`SymbolIdx` finalized targets.
    pub(super) per_symbol: Vec<ResolvedBindingTarget>,
}

/// Outcome of inspecting an assignment RHS for `BindingInit` capture.
pub(super) enum InitCapture {
    /// RHS does not represent a trackable target initializer.
    None,
    /// RHS captured as `BindingInit`.
    Captured(BindingInit),
}

/// Cached per-`InitId` qualified-name lookup avoiding repeated formatting across shared RHS targets.
#[derive(Clone, Copy)]
enum CachedInitQual {
    /// Not yet evaluated.
    Unchecked,
    /// Qualified lookup produced no import/builtin name.
    Absent,
    /// Qualified lookup interned as `TargetTextId`.
    Text(TargetTextId),
}

/// Mutable state shared across iterative symbol-target resolution passes.
struct ResolveState<'a> {
    /// Primary `BindingIdx` per symbol.
    primary_bids: &'a [BindingIdx],
    /// Stability classification per symbol.
    stability: &'a [BindingStability],
    /// Deduplicated RHS initializer pool.
    init_table: &'a BindingInitTable,
    /// Finalized Python semantic tables for qualified-name and occurrence resolution.
    semantic: &'a PySemantic,
    /// Deduplicated structured target entries (`(QualPrefix, tail)`).
    texts: Vec<TargetTextEntry>,
    /// Interner map from `TargetTextEntry` to `TargetTextId`.
    text_intern: FxHashMap<TargetTextEntry, TargetTextId>,
    /// Per-`InitId` cached qualified-name resolution.
    init_qual_cache: Vec<CachedInitQual>,
    /// Per-symbol memoization slots enabling `O(N)` resolution of arbitrary-length chains.
    memo: Vec<MemoSlot>,
    /// Per-symbol active visit epoch for `O(1)` unbounded cycle detection.
    visit_mark: Vec<u32>,
    /// Monotonic epoch counter incremented per root symbol.
    epoch: u32,
    /// Reusable stack of leading pure-alias symbols eligible for path-compression memoization.
    alias_path: Vec<usize>,
}

/// Optional leading identifier prepended before attribute segments in [`ResolveState::join_tail`].
#[derive(Clone, Copy)]
enum TailHead<'a> {
    /// Join attribute segments only (import prefix supplies the module/member root).
    None,
    /// Prepend root builtin identifier before attribute segments.
    Ident(&'a str),
}

impl ResolveState<'_> {
    /// Intern structured `entry` into `self.texts`, returning its shared `TargetTextId`.
    fn intern_entry(&mut self, entry: TargetTextEntry) -> TargetTextId {
        if let Some(&id) = self.text_intern.get(&entry) {
            return id;
        }
        let id = TargetTextId(u32::try_from(self.texts.len()).unwrap_or(u32::MAX));
        self.texts.push(entry.clone());
        self.text_intern.extend([(entry, id)]);
        id
    }

    /// Intern a direct un-prefixed identifier slice into `self.texts`.
    fn intern_str(&mut self, text: &str) -> TargetTextId {
        self.intern_entry(TargetTextEntry {
            prefix: QualPrefix::NONE,
            tail: CompactString::from(text),
        })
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

    /// Resolve and cache the structured qualified target for `init_id`'s `QualChain` without copying module prefixes.
    fn resolve_init_qual(&mut self, init_id: InitId, chain: &QualChain) -> ResolvedBindingTarget {
        let pos = usize::try_from(init_id.0).unwrap_or(usize::MAX);
        match self.init_qual_cache.get(pos).copied() {
            Some(CachedInitQual::Text(id)) => return ResolvedBindingTarget::Text(id),
            Some(CachedInitQual::Absent) => return ResolvedBindingTarget::Absent,
            Some(CachedInitQual::Unchecked) | None => {}
        }
        let head_key = SemanticTarget {
            span: chain.head,
            kind: RuffNodeKind::ExprName,
        };
        let resolved = match self.semantic.occurrences.get(&head_key) {
            Some(&occ)
                if semantic_qual::has_valid_prefix(
                    occ.qual_prefix,
                    &self.semantic.module_prefixes,
                    &self.semantic.import_prefixes,
                ) == Flag::Raised =>
            {
                let tail = match occ.qual_prefix.decode() {
                    QualPrefixKind::Builtin => {
                        Self::join_tail(TailHead::Ident(chain.head_name.as_str()), &chain.attrs)
                    }
                    QualPrefixKind::Import(_) => Self::join_tail(TailHead::None, &chain.attrs),
                    QualPrefixKind::None => CompactString::const_new(""),
                };
                let id = self.intern_entry(TargetTextEntry {
                    prefix: occ.qual_prefix,
                    tail,
                });
                CachedInitQual::Text(id)
            }
            Some(_) | None => CachedInitQual::Absent,
        };
        if let Some(slot) = self.init_qual_cache.get_mut(pos) {
            *slot = resolved;
        }
        match resolved {
            CachedInitQual::Text(id) => ResolvedBindingTarget::Text(id),
            CachedInitQual::Absent | CachedInitQual::Unchecked => ResolvedBindingTarget::Absent,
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

    /// Materialize a `DirectCallee` into a finalized `ResolvedBindingTarget`.
    fn callee_outcome(&mut self, callee: DirectCallee<'_>) -> ResolvedBindingTarget {
        match callee {
            DirectCallee::Ident(text) => ResolvedBindingTarget::Text(self.intern_str(text)),
            DirectCallee::None => ResolvedBindingTarget::Absent,
        }
    }

    /// Resolve one memoized hit against the active `expect` / `direct_callee` state.
    fn resolve_cached(
        &mut self,
        cached: ResolvedBindingTarget,
        expect: TargetExpectation,
        direct_callee: DirectCallee<'_>,
    ) -> ResolvedBindingTarget {
        match cached {
            ResolvedBindingTarget::Text(id) => ResolvedBindingTarget::Text(id),
            ResolvedBindingTarget::StringLiteral(span) => {
                if expect == TargetExpectation::TextOnly {
                    self.callee_outcome(direct_callee)
                } else {
                    ResolvedBindingTarget::StringLiteral(span)
                }
            }
            ResolvedBindingTarget::Absent => self.callee_outcome(direct_callee),
        }
    }

    /// Look up the next alias target index when `rhs` resolves to a different stable binding with an init.
    fn next_alias_idx(&self, rhs: ScopedSpan, cur_idx: usize) -> NextHop {
        if let SymbolLookup::Found(next_sym) = self.occ_symbol(rhs)
            && let Ok(next_idx) = usize::try_from(next_sym.0)
            && next_idx != cur_idx
            && self.stability.get(next_idx).copied() == Some(BindingStability::Stable)
            && self
                .primary_bids
                .get(next_idx)
                .is_some_and(|next_bid| self.init_table.by_binding.contains_key(next_bid))
        {
            NextHop::Follow(next_idx)
        } else {
            NextHop::Stop
        }
    }

    /// Advance one step on a `BindingInit::Alias` initializer.
    fn step_alias(
        &mut self,
        cur_idx: usize,
        init_id: InitId,
        rhs: ScopedSpan,
        chain: &InitChain,
        direct_name: &DirectName,
        direct_callee: DirectCallee<'_>,
    ) -> ResolveStep {
        if let InitChain::Chain(qual_chain) = chain {
            let qual = self.resolve_init_qual(init_id, qual_chain);
            if !matches!(qual, ResolvedBindingTarget::Absent) {
                return ResolveStep::Done(qual);
            }
        }
        if let NextHop::Follow(next_idx) = self.next_alias_idx(rhs, cur_idx) {
            return ResolveStep::Advance(next_idx);
        }
        let target = match direct_name {
            DirectName::Ident(text) => ResolvedBindingTarget::Text(self.intern_str(text)),
            DirectName::None => self.callee_outcome(direct_callee),
        };
        ResolveStep::Done(target)
    }

    /// Follow unreassigned alias and call chains iteratively from `start_idx` with unbounded cycle detection.
    fn resolve_symbol(&mut self, start_idx: usize) -> ResolvedBindingTarget {
        if let Some(MemoSlot::Done(cached)) = self.memo.get(start_idx).copied() {
            return cached;
        }
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.visit_mark.fill(0);
            self.epoch = 1;
        }
        let epoch = self.epoch;
        self.alias_path.clear();
        if self.alias_path.capacity() > SEMANTIC_AUX_SOFT_CAP {
            self.alias_path.shrink_to(SEMANTIC_AUX_SOFT_CAP);
        }

        let mut cur_idx = start_idx;
        let mut expect = TargetExpectation::Any;
        let mut direct_callee = DirectCallee::None;
        let mut recording_pure_aliases = Flag::Raised;
        let mut hit_cycle = Flag::Lowered;

        let outcome = loop {
            if let Some(MemoSlot::Done(cached)) = self.memo.get(cur_idx).copied() {
                break self.resolve_cached(cached, expect, direct_callee);
            }
            if self.stability.get(cur_idx).copied() != Some(BindingStability::Stable) {
                break self.callee_outcome(direct_callee);
            }
            let Some(mark) = self.visit_mark.get_mut(cur_idx) else {
                break self.callee_outcome(direct_callee);
            };
            if *mark == epoch {
                hit_cycle = Flag::Raised;
                break self.callee_outcome(direct_callee);
            }
            *mark = epoch;

            let Some(&bid) = self.primary_bids.get(cur_idx) else {
                break self.callee_outcome(direct_callee);
            };
            let InitLookup::Found(init_id, init) = self.init_table.get_by_binding(bid) else {
                break self.callee_outcome(direct_callee);
            };
            match init {
                BindingInit::StringLiteral(span) => {
                    break self.resolve_cached(
                        ResolvedBindingTarget::StringLiteral(*span),
                        expect,
                        direct_callee,
                    );
                }
                BindingInit::Alias {
                    rhs,
                    chain,
                    direct_name,
                } => {
                    if recording_pure_aliases == Flag::Raised {
                        self.alias_path.push(cur_idx);
                    }
                    match self.step_alias(cur_idx, init_id, *rhs, chain, direct_name, direct_callee)
                    {
                        ResolveStep::Advance(next_idx) => cur_idx = next_idx,
                        ResolveStep::Done(target) => break target,
                    }
                }
                BindingInit::Call {
                    func,
                    chain,
                    direct_name,
                } => {
                    recording_pure_aliases = Flag::Lowered;
                    if let InitChain::Chain(qual_chain) = chain {
                        let qual = self.resolve_init_qual(init_id, qual_chain);
                        if !matches!(qual, ResolvedBindingTarget::Absent) {
                            break qual;
                        }
                    }
                    if let DirectName::Ident(text) = direct_name {
                        direct_callee = DirectCallee::Ident(text);
                    }
                    if let SymbolLookup::Found(callee_sym) = self.occ_symbol(*func)
                        && let Ok(next_idx) = usize::try_from(callee_sym.0)
                        && next_idx != cur_idx
                    {
                        expect = TargetExpectation::TextOnly;
                        cur_idx = next_idx;
                        continue;
                    }
                    break self.callee_outcome(direct_callee);
                }
            }
        };

        if let Some(slot) = self.memo.get_mut(start_idx) {
            *slot = MemoSlot::Done(outcome);
        }
        if hit_cycle == Flag::Lowered || matches!(outcome, ResolvedBindingTarget::Absent) {
            for &path_idx in &self.alias_path {
                if let Some(slot) = self.memo.get_mut(path_idx) {
                    *slot = MemoSlot::Done(outcome);
                }
            }
        }
        outcome
    }
}

/// Outcome of advancing one `BindingInit::Alias` hop.
#[derive(Clone, Copy)]
enum ResolveStep {
    /// Continue iterating at the next symbol index.
    Advance(usize),
    /// Chain terminated with a finalized target.
    Done(ResolvedBindingTarget),
}

/// Decision for whether an alias hop should advance to another symbol index.
#[derive(Clone, Copy)]
enum NextHop {
    /// Stop chasing and materialize the direct name.
    Stop,
    /// Follow the resolved next stable symbol index.
    Follow(usize),
}

/// Lazily build [`BindingTargetTable`] for every finalized symbol on first `BindingTarget` query.
pub(in super::super) fn build_lazy_targets(
    module: &Mod,
    annotations: &StringAnnotations,
    semantic: &PySemantic,
) -> BindingTargetTable {
    let mut init_table = BindingInitTable::new();
    match module {
        Mod::Module(mod_body) => {
            collect::collect_stmt_inits(&mod_body.body, semantic, &mut init_table);
        }
        Mod::Expression(expr_mod) => {
            let mut expr_stack = Vec::new();
            collect::collect_expr_inits(
                AnnotationOrigin::Main,
                &expr_mod.body,
                semantic,
                &mut expr_stack,
                &mut init_table,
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
            &mut init_table,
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
    let count = primary_bids.len();
    let mut state = ResolveState {
        primary_bids: &primary_bids,
        stability: &stability,
        init_table: &init_table,
        semantic,
        texts: Vec::new(),
        text_intern: FxHashMap::with_hasher(FxBuildHasher),
        init_qual_cache: vec![CachedInitQual::Unchecked; init_table.inits.len()],
        memo: vec![MemoSlot::Pending; count],
        visit_mark: vec![0_u32; count],
        epoch: 0,
        alias_path: Vec::new(),
    };
    let mut per_symbol = Vec::with_capacity(count);
    for idx in 0..count {
        per_symbol.push(state.resolve_symbol(idx));
    }
    BindingTargetTable {
        texts: state.texts,
        per_symbol,
    }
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
