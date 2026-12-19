// ignore: idiomatic.arch/file-length - Cohesive per-file witness evaluator combining domain/need evaluation, bitset/cache primitives, and WitnessRunService after schema-shape and types-shape consolidation.
//! Per-file witness evaluator, bitset/cache primitives, and `WitnessRunService`.
use super::constants::INLINE_LITERAL_IDS;
use super::constants::{
    BITS_PER_WORD, LITERAL_LIST_END, PREDICATE_HASH_MUL, SCOPE_HASH_MUL, TAG_CACHE_SLOTS,
    UNSUPPORTED_SCOPE,
};
use super::types::CutBindingOutcome;
use super::types::CutVerdict;
use super::types::LiteralIdSet;
use super::types::RemainingWords;
use super::types::UncutRootOutcome;
use super::types::{
    BitHit, BitWord, DistinctWordScan, DomainMemoAnswer, DomainPrecision, FactSlotStatus,
    LazyFactIndex, LazyFactWordCache, LiteralPosIndex, NeedMemoAnswer, PosLink, PredicateTag,
    PreparedTagProbe, SlotVerdict, TagSlotTable, TaggedSlot, WitnessBitMask, WitnessEvalState,
    WitnessRunPolicies,
};
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, ConjunctionKind, DomainId, NeedId, Polarity, ReachMode, RootIndex,
    ScopeTag, ScreenDomain, ScreenNeed as Need, StepDirection, SyntaxOnlyFlag, WitnessEdge,
    WitnessProgram,
};
use crate::screen::concepts::fact_words::interface::FactWordsSessionServicePort as _;
use crate::screen::concepts::probe::interface::{ProbeServicePort, ProbeSessionServicePort as _};
use crate::screen::concepts::witness_evaluation::interface::WitnessEvaluationServicePort;
use crate::screen::concepts::witness_run::interface::WitnessRunServicePort;
use crate::screen::concepts::witness_run::interface::WitnessRunSessionServicePort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::{BitAnd, BitOr};

use crate::screen::concepts::fact_words::interface::FactWordsServicePort;
use crate::screen::concepts::probe::types::CompiledWordMatcher;
use crate::screen::concepts::probe::types::PatternCheck;
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort as _;
use crate::screen::concepts::word_patterns::types::{
    CompiledOutcome, CompiledPattern, PatternMatch, PatternText,
};
use crate::screen::constants::EMPTY_BYTES;
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    DomainDemand, ExactMaskRange, NodeSet, PositionWords, ProjectionCoverage, ScreenCount,
    ScreenOutcome, ScreenPoint, ScreenScratch, Screens, Verdict,
};
use DomainMemoAnswer as Ans;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashSet;
use ryo_operators::prepare::types::FrontierPlace;
use ryo_plan::lower::types::BindingNumber;
use ryo_symbols::lookup::types::{TextBytes, TextId, TextLookup};
use ryo_table::table::types::{ByteSpan, Count, Position};
use ryo_tree::tree_read::types::{
    Element, ElementSlices, FieldCode, FileColumns, FileSummary, KindBits, Presence,
};

impl WitnessBitMask {
    /// Pre-allocates zeroed bitset words up to `max_pos` inclusive.
    #[must_use = "Fill the pre-sized WitnessBitMask with node positions."]
    pub(crate) fn with_max_position(max_pos: Position) -> Self {
        let raw = usize::try_from(u32::from(max_pos)).unwrap_or(0_usize);
        Self {
            words: vec![BitWord(0_u64); (raw / BITS_PER_WORD).saturating_add(1_usize)],
        }
    }
    /// Count occupied positions.
    fn popcount(&self) -> Count {
        Count::from(self.words.iter().fold(0_usize, |acc, word| {
            acc.saturating_add(usize::try_from(word.0.count_ones()).unwrap_or(0_usize))
        }))
    }

    /// Indexes any unindexed tail of `words` (skipping sentinel `TextId(0)` internal AST positions)
    /// and returns all tree positions holding `target`.
    pub(crate) fn positions_of(
        index: &mut LiteralPosIndex,
        target: TextId,
        words: &[TextId],
    ) -> Self {
        let end = PosLink(LITERAL_LIST_END);
        let zero = TextId::from(0_u32);
        if target == zero {
            let mut mask = WitnessBitMask::default();
            for (idx, &word) in words.iter().enumerate() {
                if word == zero
                    && let Ok(pos_u32) = u32::try_from(idx)
                {
                    mask.extend([Position::from(pos_u32)]);
                }
            }
            return mask;
        }
        let already = index.previous.len();
        if let Some(tail) = words.get(already..) {
            index.previous.reserve(tail.len());
            for &word in tail {
                if word == zero {
                    index.previous.push(end);
                    continue;
                }
                let pos_u32 = u32::try_from(index.previous.len()).unwrap_or(LITERAL_LIST_END);
                let prev = index.heads.insert(word, PosLink(pos_u32)).unwrap_or(end);
                index.previous.push(prev);
            }
            let added = index.previous.len().saturating_sub(already);
            index.scanned_delta =
                Count::from(usize::from(index.scanned_delta).saturating_add(added));
        }
        let mut mask = WitnessBitMask::default();
        let mut cursor = index.heads.get(&target).copied().unwrap_or(end);
        while cursor != end {
            mask.extend([Position::from(cursor.0)]);
            let next_idx = usize::try_from(cursor.0).unwrap_or(usize::MAX);
            cursor = index.previous.get(next_idx).copied().unwrap_or(end);
        }
        mask
    }
}

impl Extend<Position> for WitnessBitMask {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = Position>,
    {
        for position in iter {
            let raw = usize::try_from(u32::from(position)).unwrap_or(0_usize);
            let word_idx = raw / BITS_PER_WORD;
            if self.words.len() <= word_idx {
                self.words.resize(word_idx + 1_usize, BitWord(0_u64));
            }
            if let Some(word) = self.words.get_mut(word_idx) {
                word.0 |= 1_u64 << (raw % BITS_PER_WORD);
            }
        }
    }
}
impl From<(&WitnessBitMask, Position)> for BitHit {
    fn from((mask, position): (&WitnessBitMask, Position)) -> Self {
        let raw = usize::try_from(u32::from(position)).unwrap_or(0_usize);
        let hit = mask
            .words
            .get(raw / BITS_PER_WORD)
            .is_some_and(|word| (word.0 & (1_u64 << (raw % BITS_PER_WORD))) != 0_u64);
        if hit { BitHit::Present } else { BitHit::Absent }
    }
}
impl From<&WitnessBitMask> for BitHit {
    fn from(mask: &WitnessBitMask) -> Self {
        if mask.words.iter().any(|word| word.0 != 0_u64) {
            BitHit::Present
        } else {
            BitHit::Absent
        }
    }
}

impl BitAnd for &WitnessBitMask {
    type Output = WitnessBitMask;
    fn bitand(self, rhs: Self) -> WitnessBitMask {
        WitnessBitMask {
            words: self
                .words
                .iter()
                .zip(&rhs.words)
                .map(|(lhs, rhs)| BitWord(lhs.0 & rhs.0))
                .collect(),
        }
    }
}
impl BitOr for &WitnessBitMask {
    type Output = WitnessBitMask;
    fn bitor(self, rhs: Self) -> WitnessBitMask {
        let len = self.words.len().max(rhs.words.len());
        let words = (0_usize..len)
            .map(|idx| {
                BitWord(
                    self.words.get(idx).copied().unwrap_or_default().0
                        | rhs.words.get(idx).copied().unwrap_or_default().0,
                )
            })
            .collect();
        WitnessBitMask { words }
    }
}
impl LazyFactIndex {
    /// Drops all cached value-to-position maps at a file boundary.
    fn clear(&mut self) {
        self.columns.clear();
    }
}

impl LazyFactWordCache {
    /// Drops all per-column distinct word caches at a file boundary while keeping scratch capacity.
    fn clear(&mut self) {
        self.columns.clear();
        self.unique_scratch.clear();
    }
}

impl LiteralPosIndex {
    /// Clears the inverted index and resets the last-file delta at a file boundary.
    fn clear(&mut self) {
        self.heads.clear();
        self.previous.clear();
        self.scanned_delta = Count::from(0_usize);
    }
}

impl DistinctWordScan {
    /// Clear touched words before reading the next file.
    fn clear(&mut self) {
        for word in self.unique.drain(..) {
            let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
            if let Some(slot) = self.seen.get_mut(raw / BITS_PER_WORD) {
                slot.0 = 0_u64;
            }
        }
        self.cursor = Count::from(0_usize);
    }
}

impl DomainPrecision {
    /// Combines two precisions; the result is `Exact` only when both operands are `Exact`.
    fn combine(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact, Self::Exact) => Self::Exact,
            (Self::Exact | Self::Approximate, Self::Approximate)
            | (Self::Approximate, Self::Exact) => Self::Approximate,
        }
    }
}

impl DomainMemoAnswer {
    /// Wraps an exact materialized node bitset.
    #[must_use = "Return an exact DomainMemoAnswer from a fully constrained domain."]
    pub(crate) const fn exact(mask: WitnessBitMask) -> Self {
        Self::Nodes {
            mask,
            precision: DomainPrecision::Exact,
        }
    }

    /// Wraps an approximate superset node bitset that must not certify exact outputs.
    #[must_use = "Return an approximate DomainMemoAnswer when an operand was unconstrained."]
    pub(crate) const fn approx(mask: WitnessBitMask) -> Self {
        Self::Nodes {
            mask,
            precision: DomainPrecision::Approximate,
        }
    }
}

impl WitnessEvalState {
    /// Resets all file-local evaluation state while preserving `tag_cache` across files.
    fn reset_file(&mut self, need_count: Count, domain_count: Count, fact_count: Count) {
        self.fact_index.clear();
        self.fact_words.clear();
        self.literal_positions.clear();
        self.distinct_words.clear();
        self.need_answers.clear();
        self.need_answers
            .resize(usize::from(need_count), NeedMemoAnswer::Pending);
        self.domain_answers.clear();
        self.domain_answers
            .resize(usize::from(domain_count), DomainMemoAnswer::Pending);
        if let Some(any_slot) = self.domain_answers.get_mut(DOMAIN_ANY.0) {
            *any_slot = DomainMemoAnswer::Unconstrained;
        }
        if let Some(empty_slot) = self.domain_answers.get_mut(DOMAIN_EMPTY.0) {
            *empty_slot = DomainMemoAnswer::exact(WitnessBitMask::default());
        }
        self.fact_status.clear();
        self.fact_status
            .resize(usize::from(fact_count), FactSlotStatus::Unread);
        self.active_bindings.clear();
        self.distinct_pairs = Count::from(0_usize);
    }
    /// Set up a test file and verify each requested memo has exactly its declared size.
    #[cfg(test)]
    pub(crate) fn start_test_file(
        &mut self,
        need_count: Count,
        domain_count: Count,
        fact_count: Count,
    ) {
        self.reset_file(need_count, domain_count, fact_count);
        assert_eq!(self.need_answers.len(), usize::from(need_count));
        assert_eq!(self.domain_answers.len(), usize::from(domain_count));
        assert_eq!(self.fact_status.len(), usize::from(fact_count));
    }
}

impl From<(&mut TagSlotTable, ScopeTag, Count)> for PreparedTagProbe {
    fn from((cache, scope, predicate): (&mut TagSlotTable, ScopeTag, Count)) -> Self {
        let Ok(pred_u32) = u32::try_from(usize::from(predicate)) else {
            return PreparedTagProbe {
                scope,
                predicate: None,
                base_hash: Count::from(0_usize),
            };
        };
        if scope.0 == UNSUPPORTED_SCOPE {
            return PreparedTagProbe {
                scope,
                predicate: None,
                base_hash: Count::from(0_usize),
            };
        }
        if cache.slots.is_empty() {
            cache.slots.resize(TAG_CACHE_SLOTS, TaggedSlot::default());
        }
        let scope_mix = usize::try_from(scope.0 ^ (scope.0 >> 32_u32)).unwrap_or(usize::MAX);
        let base_hash = usize::from(predicate).wrapping_mul(PREDICATE_HASH_MUL)
            ^ scope_mix.wrapping_mul(SCOPE_HASH_MUL);
        PreparedTagProbe {
            scope,
            predicate: Some(PredicateTag(pred_u32)),
            base_hash: Count::from(base_hash),
        }
    }
}
/// Filters `candidates` by direct neighbor membership against `set` using cardinality-guided direction.
fn filter_direct_edge_candidates(
    tree: &FileColumns,
    direction: StepDirection,
    candidates: &WitnessBitMask,
    set: &WitnessBitMask,
) -> WitnessBitMask {
    let mut out = WitnessBitMask::default();
    match direction {
        StepDirection::ToChild => {
            if usize::from(set.popcount())
                <= usize::from(candidates.popcount()).saturating_mul(2_usize)
            {
                for target_pos in NodeSet::from_words(&set.words) {
                    let parent = Element::from((tree, target_pos)).parent;
                    if parent != target_pos && BitHit::from((candidates, parent)) == BitHit::Present
                    {
                        out.extend([parent]);
                    }
                }
            } else {
                for pos in NodeSet::from_words(&candidates.words) {
                    if Element::from((tree, pos))
                        .children
                        .iter()
                        .copied()
                        .any(|child| BitHit::from((set, child)) == BitHit::Present)
                    {
                        out.extend([pos]);
                    }
                }
            }
        }
        StepDirection::ToParent => {
            if usize::from(set.popcount()).saturating_mul(4_usize)
                < usize::from(candidates.popcount())
            {
                for target_pos in NodeSet::from_words(&set.words) {
                    for &child in Element::from((tree, target_pos)).children {
                        if child != target_pos
                            && BitHit::from((candidates, child)) == BitHit::Present
                        {
                            out.extend([child]);
                        }
                    }
                }
            } else {
                for pos in NodeSet::from_words(&candidates.words) {
                    let parent = Element::from((tree, pos)).parent;
                    if parent != pos && BitHit::from((set, parent)) == BitHit::Present {
                        out.extend([pos]);
                    }
                }
            }
        }
    }
    out
}

/// Filters `candidates` by transitive ancestor/descendant membership against `set`.
fn filter_transitive_edge_candidates(
    tree: &FileColumns,
    direction: StepDirection,
    candidates: &WitnessBitMask,
    set: &WitnessBitMask,
) -> WitnessBitMask {
    let mut out = WitnessBitMask::default();
    match direction {
        StepDirection::ToChild => {
            let parents = ElementSlices::from(tree).parents;
            let mut visited = WitnessBitMask::default();
            for target_pos in NodeSet::from_words(&set.words) {
                let mut cur = target_pos;
                loop {
                    let idx = usize::try_from(u32::from(cur)).unwrap_or(usize::MAX);
                    let Some(&parent) = parents.get(idx) else {
                        break;
                    };
                    if parent == cur || BitHit::from((&visited, parent)) == BitHit::Present {
                        break;
                    }
                    visited.extend([parent]);
                    if BitHit::from((candidates, parent)) == BitHit::Present {
                        out.extend([parent]);
                    }
                    cur = parent;
                }
            }
        }
        StepDirection::ToParent => {
            if usize::from(set.popcount()).saturating_mul(8_usize)
                < usize::from(candidates.popcount())
            {
                let mut visited = WitnessBitMask::default();
                let mut stack: Vec<Position> = Vec::new();
                for target_pos in NodeSet::from_words(&set.words) {
                    for &child in Element::from((tree, target_pos)).children {
                        if child != target_pos && BitHit::from((&visited, child)) == BitHit::Absent
                        {
                            visited.extend([child]);
                            stack.push(child);
                        }
                    }
                }
                while let Some(cur) = stack.pop() {
                    if BitHit::from((candidates, cur)) == BitHit::Present {
                        out.extend([cur]);
                    }
                    for &child in Element::from((tree, cur)).children {
                        if child != cur && BitHit::from((&visited, child)) == BitHit::Absent {
                            visited.extend([child]);
                            stack.push(child);
                        }
                    }
                }
            } else {
                let parents = ElementSlices::from(tree).parents;
                for pos in NodeSet::from_words(&candidates.words) {
                    let mut cur = pos;
                    loop {
                        let idx = usize::try_from(u32::from(cur)).unwrap_or(usize::MAX);
                        let Some(&parent) = parents.get(idx) else {
                            break;
                        };
                        if parent == cur {
                            break;
                        }
                        if BitHit::from((set, parent)) == BitHit::Present {
                            out.extend([pos]);
                            break;
                        }
                        cur = parent;
                    }
                }
            }
        }
    }
    out
}

/// Filters `candidates` by direct or transitive neighbor membership against `targets`.
fn filter_edge_candidates(
    tree: &FileColumns,
    edge: WitnessEdge,
    candidates: &WitnessBitMask,
    targets: &DomainMemoAnswer,
) -> WitnessBitMask {
    match (edge.reach, targets) {
        (ReachMode::Direct, Ans::Nodes { mask: set, .. }) => {
            filter_direct_edge_candidates(tree, edge.direction, candidates, set)
        }
        (ReachMode::Transitive, Ans::Nodes { mask: set, .. }) => {
            filter_transitive_edge_candidates(tree, edge.direction, candidates, set)
        }
        (ReachMode::Direct | ReachMode::Transitive, Ans::Unconstrained | Ans::Pending) => {
            let mut out = WitnessBitMask::default();
            match edge.direction {
                StepDirection::ToChild => {
                    for pos in NodeSet::from_words(&candidates.words) {
                        if !Element::from((tree, pos)).children.is_empty() {
                            out.extend([pos]);
                        }
                    }
                }
                StepDirection::ToParent => {
                    for pos in NodeSet::from_words(&candidates.words) {
                        let parent = Element::from((tree, pos)).parent;
                        if parent != pos {
                            out.extend([pos]);
                        }
                    }
                }
            }
            out
        }
    }
}

/// Last tested word cached across positions in `intersect_mask_text_matching`.
#[derive(Clone, Copy)]
struct LastFilteredWord {
    /// Previously tested word identifier.
    word: TextId,
    /// Cached match outcome for `word`.
    hit: PatternMatch,
}

/// Maximum recursion depth for pure literal-text disjunction inspection.
const MAX_TEXT_DISJUNCTION_DEPTH: usize = 32_usize;

/// Reports whether `id` is a pure tree of `ScreenDomain::Text` and `ScreenDomain::Either`
/// (with no lazy edge overrides) that can be evaluated by direct word lookup without building
/// `LiteralPosIndex`.
fn is_pure_text_literals(program: &WitnessProgram, id: DomainId, depth: Count) -> Presence {
    let level = usize::from(depth);
    if level >= MAX_TEXT_DISJUNCTION_DEPTH {
        return Presence::Absent;
    }
    if matches!(program.edges.get(id.0), Some(Some(_))) {
        return Presence::Absent;
    }
    match program.domains.get(id.0) {
        Some(ScreenDomain::Text(_)) => Presence::Present,
        Some(ScreenDomain::Either { left, right }) => {
            let next = Count::from(level.saturating_add(1_usize));
            if is_pure_text_literals(program, *left, next) == Presence::Present
                && is_pure_text_literals(program, *right, next) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        _ => Presence::Absent,
    }
}

/// Reports whether a pure `Text`/`Either` domain tree contains the empty string literal `""`.
fn pure_text_has_empty_literal(program: &WitnessProgram, id: DomainId, depth: Count) -> Presence {
    let level = usize::from(depth);
    if level >= MAX_TEXT_DISJUNCTION_DEPTH {
        return Presence::Present;
    }
    match program.domains.get(id.0) {
        Some(ScreenDomain::Text(spelling)) if spelling.0.is_empty() => Presence::Present,
        Some(ScreenDomain::Either { left, right }) => {
            let next = Count::from(level.saturating_add(1_usize));
            if pure_text_has_empty_literal(program, *left, next) == Presence::Present
                || pure_text_has_empty_literal(program, *right, next) == Presence::Present
            {
                Presence::Present
            } else {
                Presence::Absent
            }
        }
        _ => Presence::Absent,
    }
}

impl LiteralIdSet {
    /// Creates an empty stack-backed `LiteralIdSet`.
    fn empty() -> Self {
        Self {
            inline: [TextId::from(0_u32); INLINE_LITERAL_IDS],
            len: Count::from(0_usize),
            overflow: Vec::new(),
        }
    }

    /// Reports whether no literal ids were found in the file dictionary.
    fn is_empty(&self) -> Presence {
        if usize::from(self.len) == 0_usize {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Returns the sole id when exactly one literal id is present.
    fn single(&self) -> Option<TextId> {
        if usize::from(self.len) == 1_usize && self.overflow.is_empty() {
            self.inline.first().copied()
        } else {
            None
        }
    }

    /// Tests membership of `word` in the collected set.
    fn contains(&self, word: TextId) -> Presence {
        let present = self
            .inline
            .get(..usize::from(self.len))
            .is_some_and(|slice| slice.contains(&word))
            || self.overflow.contains(&word);
        if present {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Inserts `word` if not already present.
    fn insert(&mut self, word: TextId) {
        if self.contains(word) == Presence::Present {
            return;
        }
        let count = usize::from(self.len);
        if let Some(slot) = self.inline.get_mut(count) {
            *slot = word;
            self.len = Count::from(count.saturating_add(1_usize));
        } else {
            self.overflow.push(word);
        }
    }

    /// Reports whether any collected literal id occurs at least once in `words`.
    fn any_present_in(&self, scan: &mut DistinctWordScan, words: &[TextId]) -> Presence {
        let inline_hit = self
            .inline
            .get(..usize::from(self.len))
            .is_some_and(|slice| {
                slice
                    .iter()
                    .any(|&word| BitHit::from((&mut *scan, words, word)) == BitHit::Present)
            });
        if inline_hit
            || self
                .overflow
                .iter()
                .any(|&word| BitHit::from((&mut *scan, words, word)) == BitHit::Present)
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
}

/// Collects dictionary word ids for a pure `Text`/`Either` domain tree from `file`.
fn collect_pure_text_literal_ids_from_file<F>(
    file: &F,
    program: &WitnessProgram,
    id: DomainId,
    out: &mut LiteralIdSet,
) where
    F: ScreenFileServicePort,
{
    match program.domains.get(id.0) {
        Some(ScreenDomain::Text(spelling)) => {
            if let TextLookup::Found(word_id) = file.find(TextBytes::from(spelling.0.as_bytes())) {
                out.insert(word_id);
            }
        }
        Some(ScreenDomain::Either { left, right }) => {
            collect_pure_text_literal_ids_from_file(file, program, *left, out);
            collect_pure_text_literal_ids_from_file(file, program, *right, out);
        }
        _ => {}
    }
}

/// Estimated node cardinality of an unmaterialized shape domain for cheap join ordering.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DomainCardinality {
    /// Exact element count from the prebuilt tree posting list.
    Known(Count),
    /// Cardinality not available in O(1).
    Unknown,
}

/// Stack-first set of `ByteSpan`s avoiding heap allocation for small `SameSpan` intersections.
struct SpanSet {
    /// Inline storage for up to 8 distinct spans.
    inline: [ByteSpan; 8_usize],
    /// Number of valid spans in `inline`.
    len: Count,
    /// Overflow hash set when more than 8 distinct spans are collected.
    overflow: FxHashSet<ByteSpan>,
}

impl SpanSet {
    /// Constructs an empty `SpanSet`.
    fn empty() -> Self {
        Self {
            inline: [ByteSpan::NO_SPAN; 8_usize],
            len: Count::from(0_usize),
            overflow: FxHashSet::default(),
        }
    }

    /// Inserts `span` into the set.
    fn insert(&mut self, span: ByteSpan) {
        if self.contains(span) == Presence::Present {
            return;
        }
        let count = usize::from(self.len);
        if let Some(slot) = self.inline.get_mut(count) {
            *slot = span;
            self.len = Count::from(count.saturating_add(1_usize));
        } else {
            let _inserted = self.overflow.insert(span);
        }
    }

    /// Reports whether `span` is present in the set.
    fn contains(&self, span: ByteSpan) -> Presence {
        let present = self
            .inline
            .get(..usize::from(self.len))
            .is_some_and(|slice| slice.contains(&span))
            || self.overflow.contains(&span);
        if present {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
}

/// Checks whether a file tree has at least one non-root element in O(1) typical time.
fn tree_has_any_parent(tree: &FileColumns) -> NeedMemoAnswer {
    let parents = ElementSlices::from(tree).parents;
    for (idx, &parent) in parents.iter().enumerate() {
        if u32::try_from(idx) != Ok(u32::from(parent)) {
            return NeedMemoAnswer::MayHold;
        }
    }
    NeedMemoAnswer::Empty
}

/// Paired witness-run session and answer returned by by-value domain and need transitions.
struct EvalStep<State, Out> {
    /// Updated session continuing checks evaluation.
    next: State,
    /// Computed memo answer for the step.
    value: Out,
}

/// Witness evaluator with selected guard, fact reader, and recorder.
pub(super) struct WitnessRunService<P> {
    /// Shared guard, word-match, and recorder policies.
    policies: P,
}

impl<P> Debug for WitnessRunService<P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(WitnessRunService))
            .finish_non_exhaustive()
    }
}

/// Borrowed per-file checks session writer binding a [`WitnessRunService`] owner, file, and scratch.
pub(super) struct WitnessSessionWriter<'a, P, F> {
    /// Borrowed owner service supplying guard, word-match, and instrumentation policies.
    owner: &'a P,
    /// Tree and projection inputs.
    file: &'a F,
    /// Exclusive scratch for this file.
    buffers: &'a mut ScreenScratch,
}

impl<'a, P, F> WitnessSessionWriter<'a, P, F> {
    /// Bind the owning witness service, file view, and exclusive scratch buffer.
    pub(super) fn with(owner: &'a P, file: &'a F, buffers: &'a mut ScreenScratch) -> Self {
        Self {
            owner,
            file,
            buffers,
        }
    }
}

impl<I: Instruments, G: ProbeServicePort, M: FactWordsServicePort>
    WitnessRunService<WitnessRunPolicies<I, G, M>>
{
    /// Bind the caller's policies once.
    pub(super) const fn new(guards: G, words: M, instruments: I) -> Self {
        Self {
            policies: WitnessRunPolicies {
                instruments,
                guards,
                words,
            },
        }
    }
}

impl<'a, P, F> From<(&'a P, &'a F, &'a mut ScreenScratch)> for WitnessSessionWriter<'a, P, F> {
    fn from((owner, file, buffers): (&'a P, &'a F, &'a mut ScreenScratch)) -> Self {
        Self::with(owner, file, buffers)
    }
}

/// Complete projected word array paired with the compiled pattern to evaluate against it.
struct ProjectedWordPattern<'f, 'p> {
    /// Projected per-position dictionary word identifiers.
    words: &'f [TextId],
    /// Compiled pattern descriptor from the witness program.
    pattern: &'p CompiledPattern,
}

/// Extracts complete projected words and a valid compiled pattern for word matching.
fn projected_word_pattern<'f, 'p>(
    word_coverage: ProjectionCoverage,
    position_words: PositionWords<'f>,
    program: &'p WitnessProgram,
    check: PatternCheck,
) -> Option<ProjectedWordPattern<'f, 'p>> {
    if word_coverage != ProjectionCoverage::Complete {
        return None;
    }
    let PositionWords::Projected(words) = position_words else {
        return None;
    };
    let pattern = program.patterns.get(check.slot.0)?;
    (!matches!(pattern.outcome, CompiledOutcome::Refused))
        .then_some(ProjectedWordPattern { words, pattern })
}

impl<Owner, F> WitnessSessionWriter<'_, Owner, F>
where
    Owner: WitnessRunServicePort,
    F: ScreenFileServicePort,
{
    /// Combines target answers and edge-filters `candidates`, extracted to keep `eval_lazy_edge` short.
    fn finish_lazy_edge_eval(
        &self,
        edge: WitnessEdge,
        cand_prec: DomainPrecision,
    ) -> DomainMemoAnswer {
        let Some(Ans::Nodes {
            mask: candidates, ..
        }) = self.buffers.eval.domain_answers.get(edge.candidates.0)
        else {
            return Ans::Unconstrained;
        };
        let Some(targets) = self.buffers.eval.domain_answers.get(edge.targets.0) else {
            return Ans::Unconstrained;
        };
        let precision = match targets {
            Ans::Nodes {
                mask: target_mask,
                precision: target_prec,
            } => {
                let prec = cand_prec.combine(*target_prec);
                if BitHit::from(target_mask) == BitHit::Absent {
                    return Ans::Nodes {
                        mask: WitnessBitMask::default(),
                        precision: prec,
                    };
                }
                prec
            }
            Ans::Unconstrained | Ans::Pending => DomainPrecision::Approximate,
        };
        let mask = filter_edge_candidates(self.file.tree(), edge, candidates, targets);
        Ans::Nodes { mask, precision }
    }

    /// Evaluate an edge only when candidates need its endpoint.
    fn eval_lazy_edge(
        self,
        program: &WitnessProgram,
        edge: WitnessEdge,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let mut this = self;
        let cand_reads_facts =
            program.syntax_only.get(edge.candidates.0).copied() == Some(SyntaxOnlyFlag::ReadsFacts);
        let target_syntax_only =
            program.syntax_only.get(edge.targets.0).copied() == Some(SyntaxOnlyFlag::SyntaxOnly);
        if cand_reads_facts && target_syntax_only {
            this = this.ensure_domain(program, edge.targets);
            if let Some(Ans::Nodes { mask, .. }) =
                this.buffers.eval.domain_answers.get(edge.targets.0)
                && BitHit::from(mask) == BitHit::Absent
            {
                return EvalStep {
                    next: this,
                    value: Ans::approx(WitnessBitMask::default()),
                };
            }
        }
        this = this.ensure_domain(program, edge.candidates);
        let (cand_mask_empty, cand_prec) =
            match this.buffers.eval.domain_answers.get(edge.candidates.0) {
                Some(Ans::Nodes { mask, precision }) => {
                    (BitHit::from(mask) == BitHit::Absent, *precision)
                }
                Some(Ans::Unconstrained | Ans::Pending) | None => {
                    return EvalStep {
                        next: this,
                        value: Ans::Unconstrained,
                    };
                }
            };
        if cand_mask_empty {
            return EvalStep {
                next: this,
                value: Ans::Nodes {
                    mask: WitnessBitMask::default(),
                    precision: cand_prec,
                },
            };
        }
        if edge.reach == ReachMode::Direct
            && matches!(
                this.buffers.eval.domain_answers.get(edge.targets.0),
                Some(Ans::Pending)
            )
            && is_pure_text_literals(program, edge.targets, Count::from(0_usize))
                == Presence::Present
            && let Some(Ans::Nodes {
                mask: candidates, ..
            }) = this.buffers.eval.domain_answers.get(edge.candidates.0)
            && let Some(direct) =
                this.filter_direct_edge_text_literals(program, edge, candidates, cand_prec)
        {
            return EvalStep {
                next: this,
                value: direct,
            };
        }
        this = this.ensure_domain(program, edge.targets);
        let value = this.finish_lazy_edge_eval(edge, cand_prec);
        EvalStep { next: this, value }
    }
    /// Fill the per-file memo for a reachable domain.
    fn ensure_domain(self, program: &WitnessProgram, id: DomainId) -> Self {
        if id == DOMAIN_ANY || id == DOMAIN_EMPTY {
            return self;
        }
        if let Some(cached) = self.buffers.eval.domain_answers.get(id.0)
            && !matches!(cached, DomainMemoAnswer::Pending)
        {
            return self;
        }
        let EvalStep { next, value } = if let Some(Some(edge)) = program.edges.get(id.0).copied() {
            self.eval_lazy_edge(program, edge)
        } else if let Some(domain) = program.domains.get(id.0) {
            self.compute_domain(program, domain)
        } else {
            EvalStep {
                next: self,
                value: DomainMemoAnswer::Unconstrained,
            }
        };
        if let Some(slot) = next.buffers.eval.domain_answers.get_mut(id.0) {
            *slot = value;
        }
        next
    }
    #[cfg(test)]
    pub(super) fn eval_domain(self, program: &WitnessProgram, id: DomainId) -> DomainMemoAnswer {
        if id == DOMAIN_ANY {
            return DomainMemoAnswer::Unconstrained;
        }
        if id == DOMAIN_EMPTY {
            return DomainMemoAnswer::exact(WitnessBitMask::default());
        }
        let next = self.ensure_domain(program, id);
        match next.buffers.eval.domain_answers.get(id.0) {
            Some(cached) => cached.clone(),
            None => DomainMemoAnswer::Unconstrained,
        }
    }
    /// Apply a required parent, child, ancestor, or descendant relationship.
    fn eval_neighbors(
        self,
        program: &WitnessProgram,
        inner: DomainId,
        direction: StepDirection,
        reach: ReachMode,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let this = self.ensure_domain(program, inner);
        let Some(DomainMemoAnswer::Nodes { mask, precision }) =
            this.buffers.eval.domain_answers.get(inner.0)
        else {
            return EvalStep {
                next: this,
                value: DomainMemoAnswer::Unconstrained,
            };
        };
        if BitHit::from(mask) == BitHit::Absent {
            let precision = *precision;
            return EvalStep {
                next: this,
                value: DomainMemoAnswer::Nodes {
                    mask: WitnessBitMask::default(),
                    precision,
                },
            };
        }
        let tree = this.file.tree();
        let mut out = WitnessBitMask::default();
        match (direction, reach) {
            (StepDirection::ToParent, ReachMode::Direct) => {
                let parents = ElementSlices::from(tree).parents;
                for pos in NodeSet::from_words(&mask.words) {
                    let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                    if let Some(&parent) = parents.get(idx)
                        && parent != pos
                    {
                        out.extend([parent]);
                    }
                }
            }
            (StepDirection::ToChild, ReachMode::Direct) => {
                for pos in NodeSet::from_words(&mask.words) {
                    for &child in Element::from((tree, pos)).children {
                        out.extend([child]);
                    }
                }
            }
            (StepDirection::ToParent, ReachMode::Transitive) => {
                let parents = ElementSlices::from(tree).parents;
                for pos in NodeSet::from_words(&mask.words) {
                    let mut cur = pos;
                    loop {
                        let idx = usize::try_from(u32::from(cur)).unwrap_or(usize::MAX);
                        let Some(&parent) = parents.get(idx) else {
                            break;
                        };
                        if parent == cur || BitHit::from((&out, parent)) == BitHit::Present {
                            break;
                        }
                        out.extend([parent]);
                        cur = parent;
                    }
                }
            }
            (StepDirection::ToChild, ReachMode::Transitive) => {
                let mut stack: Vec<Position> = Vec::new();
                for pos in NodeSet::from_words(&mask.words) {
                    for &child in Element::from((tree, pos)).children {
                        if child != pos && BitHit::from((&out, child)) == BitHit::Absent {
                            out.extend([child]);
                            stack.push(child);
                        }
                    }
                }
                while let Some(cur) = stack.pop() {
                    for &child in Element::from((tree, cur)).children {
                        if child != cur && BitHit::from((&out, child)) == BitHit::Absent {
                            out.extend([child]);
                            stack.push(child);
                        }
                    }
                }
            }
        }
        let precision = *precision;
        EvalStep {
            next: this,
            value: DomainMemoAnswer::Nodes {
                mask: out,
                precision,
            },
        }
    }

    /// Evaluates `ScreenDomain::SameSpan(inner)` over the file's element spans.
    fn eval_same_span_domain(
        self,
        program: &WitnessProgram,
        inner: DomainId,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let this = self.ensure_domain(program, inner);
        let Some(DomainMemoAnswer::Nodes { mask, precision }) =
            this.buffers.eval.domain_answers.get(inner.0)
        else {
            return EvalStep {
                next: this,
                value: DomainMemoAnswer::Unconstrained,
            };
        };
        if BitHit::from(mask) == BitHit::Absent {
            let precision = *precision;
            return EvalStep {
                next: this,
                value: DomainMemoAnswer::Nodes {
                    mask: WitnessBitMask::default(),
                    precision,
                },
            };
        }
        let spans = ElementSlices::from(this.file.tree()).spans;
        let mut target_spans = SpanSet::empty();
        for pos in NodeSet::from_words(&mask.words) {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if let Some(&span) = spans.get(idx) {
                target_spans.insert(span);
            }
        }
        let mut out = WitnessBitMask::default();
        for (idx, &span) in spans.iter().enumerate() {
            if target_spans.contains(span) == Presence::Present
                && let Ok(pos_u32) = u32::try_from(idx)
            {
                out.extend([Position::from(pos_u32)]);
            }
        }
        let precision = *precision;
        EvalStep {
            next: this,
            value: DomainMemoAnswer::Nodes {
                mask: out,
                precision,
            },
        }
    }

    /// Filters `lhs_domain` against `ScreenDomain::SameSpan(inner)` when `inner` is a pure
    /// `Text`/`Either` domain tree, avoiding `LiteralPosIndex` construction.
    fn intersect_mask_same_span_text_literals(
        self,
        program: &WitnessProgram,
        lhs_domain: DomainId,
        inner: DomainId,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let value = (|| -> DomainMemoAnswer {
            let Some(Ans::Nodes {
                mask: lhs_mask,
                precision: lhs_prec,
            }) = buffers.eval.domain_answers.get(lhs_domain.0)
            else {
                return DomainMemoAnswer::Unconstrained;
            };
            let lhs_prec = *lhs_prec;
            if file.complete().words != ProjectionCoverage::Complete {
                return Ans::approx(lhs_mask.clone());
            }
            if pure_text_has_empty_literal(program, inner, Count::from(0_usize))
                == Presence::Present
                && core::str::from_utf8(<&[u8]>::from(file.source())).is_err()
            {
                return Ans::approx(lhs_mask.clone());
            }
            let PositionWords::Projected(words) = file.words() else {
                return Ans::approx(lhs_mask.clone());
            };
            let mut targets = LiteralIdSet::empty();
            collect_pure_text_literal_ids_from_file(file, program, inner, &mut targets);
            if targets.is_empty() == Presence::Present
                || targets.any_present_in(&mut buffers.eval.distinct_words, words)
                    == Presence::Absent
            {
                return Ans::Nodes {
                    mask: WitnessBitMask::default(),
                    precision: lhs_prec,
                };
            }
            let spans = ElementSlices::from(file.tree()).spans;
            let mut target_spans = SpanSet::empty();
            if let Some(single_id) = targets.single() {
                for (idx, &word) in words.iter().enumerate() {
                    if word == single_id
                        && let Some(&span) = spans.get(idx)
                    {
                        target_spans.insert(span);
                    }
                }
            } else {
                for (idx, &word) in words.iter().enumerate() {
                    if targets.contains(word) == Presence::Present
                        && let Some(&span) = spans.get(idx)
                    {
                        target_spans.insert(span);
                    }
                }
            }
            let mut out = WitnessBitMask::default();
            for pos in NodeSet::from_words(&lhs_mask.words) {
                let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                if spans
                    .get(idx)
                    .is_some_and(|&span| target_spans.contains(span) == Presence::Present)
                {
                    out.extend([pos]);
                }
            }
            Ans::Nodes {
                mask: out,
                precision: lhs_prec,
            }
        })();
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }

    /// Intersects an already-materialized candidate mask with `ScreenDomain::SameSpan(inner)`
    /// without scanning the entire file tree.
    fn intersect_mask_same_span(
        self,
        program: &WitnessProgram,
        lhs_domain: DomainId,
        inner: DomainId,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        if matches!(
            self.buffers.eval.domain_answers.get(inner.0),
            Some(Ans::Pending)
        ) && is_pure_text_literals(program, inner, Count::from(0_usize)) == Presence::Present
        {
            return self.intersect_mask_same_span_text_literals(program, lhs_domain, inner);
        }
        let this = self.ensure_domain(program, inner);
        let Some(Ans::Nodes {
            mask: lhs_mask,
            precision: lhs_prec,
        }) = this.buffers.eval.domain_answers.get(lhs_domain.0)
        else {
            return EvalStep {
                next: this,
                value: DomainMemoAnswer::Unconstrained,
            };
        };
        let value = match this.buffers.eval.domain_answers.get(inner.0) {
            Some(Ans::Nodes {
                mask: rhs_mask,
                precision: rhs_prec,
            }) => {
                let precision = lhs_prec.combine(*rhs_prec);
                if BitHit::from(rhs_mask) == BitHit::Absent {
                    Ans::Nodes {
                        mask: WitnessBitMask::default(),
                        precision,
                    }
                } else {
                    let spans = ElementSlices::from(this.file.tree()).spans;
                    let mut target_spans = SpanSet::empty();
                    for pos in NodeSet::from_words(&rhs_mask.words) {
                        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                        if let Some(&span) = spans.get(idx) {
                            target_spans.insert(span);
                        }
                    }
                    let mut out = WitnessBitMask::default();
                    for pos in NodeSet::from_words(&lhs_mask.words) {
                        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                        if spans
                            .get(idx)
                            .is_some_and(|&span| target_spans.contains(span) == Presence::Present)
                        {
                            out.extend([pos]);
                        }
                    }
                    Ans::Nodes {
                        mask: out,
                        precision,
                    }
                }
            }
            Some(Ans::Unconstrained | Ans::Pending) | None => Ans::approx(lhs_mask.clone()),
        };
        EvalStep { next: this, value }
    }
    /// Retain candidates whose text may match.
    fn intersect_mask_text_matching(
        self,
        program: &WitnessProgram,
        lhs_domain: DomainId,
        check: PatternCheck,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let value = (|| -> DomainMemoAnswer {
            let Some(Ans::Nodes {
                mask: lhs_mask,
                precision: lhs_precision,
            }) = buffers.eval.domain_answers.get(lhs_domain.0)
            else {
                return DomainMemoAnswer::Unconstrained;
            };
            let lhs_precision = *lhs_precision;
            let Some(ProjectedWordPattern { words, pattern }) =
                projected_word_pattern(file.complete().words, file.words(), program, check)
            else {
                return DomainMemoAnswer::approx(lhs_mask.clone());
            };
            let tag_cache = &mut buffers.eval.tag_cache;
            let matcher = CompiledWordMatcher {
                prepared: PreparedTagProbe::from((
                    &mut *tag_cache,
                    program.scope_tag,
                    Count::from(check.slot.0),
                )),
                polarity: check.polarity,
                pattern,
            };
            let word_matcher =
                <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file));
            let mut last: Option<LastFilteredWord> = None;
            let mut mask = WitnessBitMask::default();
            for pos in NodeSet::from_words(&lhs_mask.words) {
                let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                let Some(&word) = words.get(idx) else {
                    continue;
                };
                let hit = match last {
                    Some(prev) if prev.word == word => prev.hit,
                    Some(_) | None => {
                        let computed =
                            word_matcher.match_compiled_word_in_cache(matcher, word, tag_cache);
                        last = Some(LastFilteredWord {
                            word,
                            hit: computed,
                        });
                        computed
                    }
                };
                match hit {
                    PatternMatch::Unknown => return DomainMemoAnswer::approx(lhs_mask.clone()),
                    PatternMatch::Misses => {}
                    PatternMatch::Matches => mask.extend([pos]),
                }
            }
            DomainMemoAnswer::Nodes {
                mask,
                precision: lhs_precision,
            }
        })();
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }
    /// Identify all positions matching the selected pattern.
    fn eval_text_matching_domain(
        self,
        program: &WitnessProgram,
        check: PatternCheck,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let value = (|| -> DomainMemoAnswer {
            let Some(ProjectedWordPattern { words, pattern }) =
                projected_word_pattern(file.complete().words, file.words(), program, check)
            else {
                return DomainMemoAnswer::Unconstrained;
            };
            let tag_cache = &mut buffers.eval.tag_cache;
            let matcher = CompiledWordMatcher {
                prepared: PreparedTagProbe::from((
                    &mut *tag_cache,
                    program.scope_tag,
                    Count::from(check.slot.0),
                )),
                polarity: check.polarity,
                pattern,
            };
            let word_matcher =
                <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file));
            let zero_word = TextId::from(0_u32);
            let zero_match =
                word_matcher.match_compiled_word_in_cache(matcher, zero_word, tag_cache);
            if zero_match == PatternMatch::Unknown {
                return DomainMemoAnswer::Unconstrained;
            }
            let mut last = LastFilteredWord {
                word: zero_word,
                hit: zero_match,
            };
            let mut mask = WitnessBitMask::default();
            for (idx, &word) in words.iter().enumerate() {
                let hit = if word == zero_word {
                    zero_match
                } else if word == last.word {
                    last.hit
                } else {
                    let computed =
                        word_matcher.match_compiled_word_in_cache(matcher, word, tag_cache);
                    last = LastFilteredWord {
                        word,
                        hit: computed,
                    };
                    computed
                };
                match hit {
                    PatternMatch::Unknown => return DomainMemoAnswer::Unconstrained,
                    PatternMatch::Misses => {}
                    PatternMatch::Matches => {
                        if let Ok(pos_u32) = u32::try_from(idx) {
                            mask.extend([Position::from(pos_u32)]);
                        }
                    }
                }
            }
            DomainMemoAnswer::exact(mask)
        })();
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }
    /// Filters `lhs_domain` directly against `ScreenDomain::NonEmptyText` without scanning the full file.
    fn intersect_mask_non_empty_text(&self, lhs_domain: DomainId) -> DomainMemoAnswer {
        let Some(Ans::Nodes {
            mask: lhs_mask,
            precision: lhs_precision,
        }) = self.buffers.eval.domain_answers.get(lhs_domain.0)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let lhs_precision = *lhs_precision;
        if self.file.complete().words != ProjectionCoverage::Complete
            || core::str::from_utf8(<&[u8]>::from(self.file.source())).is_err()
        {
            return DomainMemoAnswer::approx(lhs_mask.clone());
        }
        let PositionWords::Projected(words) = self.file.words() else {
            return DomainMemoAnswer::approx(lhs_mask.clone());
        };
        let zero = TextId::from(0_u32);
        let empty_id = match self.file.find(TextBytes::from(EMPTY_BYTES)) {
            TextLookup::Found(found) => Some(found),
            TextLookup::Missing => None,
        };
        let mut mask = WitnessBitMask::default();
        for pos in NodeSet::from_words(&lhs_mask.words) {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if let Some(&word) = words.get(idx)
                && word != zero
                && Some(word) != empty_id
            {
                mask.extend([pos]);
            }
        }
        DomainMemoAnswer::Nodes {
            mask,
            precision: lhs_precision,
        }
    }

    /// Evaluates `ScreenDomain::NonEmptyText` over projected words under complete UTF-8 coverage.
    fn eval_non_empty_text_domain(&self) -> DomainMemoAnswer {
        if self.file.complete().words != ProjectionCoverage::Complete
            || core::str::from_utf8(<&[u8]>::from(self.file.source())).is_err()
        {
            return DomainMemoAnswer::Unconstrained;
        }
        let PositionWords::Projected(words) = self.file.words() else {
            return DomainMemoAnswer::Unconstrained;
        };
        let zero = TextId::from(0_u32);
        let empty_id = match self.file.find(TextBytes::from(EMPTY_BYTES)) {
            TextLookup::Found(found) => Some(found),
            TextLookup::Missing => None,
        };
        let mut mask = WitnessBitMask::default();
        for (idx, &word) in words.iter().enumerate() {
            if word != zero
                && Some(word) != empty_id
                && let Ok(pos_u32) = u32::try_from(idx)
            {
                mask.extend([Position::from(pos_u32)]);
            }
        }
        DomainMemoAnswer::exact(mask)
    }

    /// Intersect candidates with the union of literal postings.
    fn intersect_mask_text_literals(
        &self,
        program: &WitnessProgram,
        lhs_domain: DomainId,
        rhs: DomainId,
    ) -> DomainMemoAnswer {
        let Some(Ans::Nodes {
            mask: lhs_mask,
            precision: lhs_precision,
        }) = self.buffers.eval.domain_answers.get(lhs_domain.0)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let lhs_precision = *lhs_precision;
        if self.file.complete().words != ProjectionCoverage::Complete {
            return DomainMemoAnswer::approx(lhs_mask.clone());
        }
        if pure_text_has_empty_literal(program, rhs, Count::from(0_usize)) == Presence::Present
            && core::str::from_utf8(<&[u8]>::from(self.file.source())).is_err()
        {
            return DomainMemoAnswer::approx(lhs_mask.clone());
        }
        let PositionWords::Projected(words) = self.file.words() else {
            return DomainMemoAnswer::approx(lhs_mask.clone());
        };
        let mut targets = LiteralIdSet::empty();
        self.collect_pure_text_literal_ids(program, rhs, &mut targets);
        if targets.is_empty() == Presence::Present {
            return DomainMemoAnswer::Nodes {
                mask: WitnessBitMask::default(),
                precision: lhs_precision,
            };
        }
        let mut mask = WitnessBitMask::default();
        if let Some(single_id) = targets.single() {
            for pos in NodeSet::from_words(&lhs_mask.words) {
                let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                if words.get(idx).copied() == Some(single_id) {
                    mask.extend([pos]);
                }
            }
        } else {
            for pos in NodeSet::from_words(&lhs_mask.words) {
                let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                if words
                    .get(idx)
                    .is_some_and(|&word| targets.contains(word) == Presence::Present)
                {
                    mask.extend([pos]);
                }
            }
        }
        DomainMemoAnswer::Nodes {
            mask,
            precision: lhs_precision,
        }
    }
    /// Returns the exact O(1) posting count for a `Kind` or `Field` domain when coverage is complete.
    fn shape_cardinality(&self, program: &WitnessProgram, id: DomainId) -> DomainCardinality {
        if matches!(program.edges.get(id.0), Some(Some(_))) {
            return DomainCardinality::Unknown;
        }
        let complete = self.file.complete();
        match program.domains.get(id.0) {
            Some(ScreenDomain::Kind(kind)) if complete.kinds == ProjectionCoverage::Complete => {
                DomainCardinality::Known(Count::from(self.file.tree()[*kind].len()))
            }
            Some(ScreenDomain::Field(field)) if complete.fields == ProjectionCoverage::Complete => {
                DomainCardinality::Known(Count::from(self.file.tree()[*field].len()))
            }
            _ => DomainCardinality::Unknown,
        }
    }

    /// Filters `lhs_domain` directly against `ScreenDomain::HasParent` without allocating a full-tree mask.
    fn intersect_mask_has_parent(&self, lhs_domain: DomainId) -> DomainMemoAnswer {
        let Some(Ans::Nodes {
            mask: lhs_mask,
            precision: lhs_precision,
        }) = self.buffers.eval.domain_answers.get(lhs_domain.0)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let parents = ElementSlices::from(self.file.tree()).parents;
        let mut mask = WitnessBitMask::default();
        for pos in NodeSet::from_words(&lhs_mask.words) {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if parents.get(idx).is_some_and(|&parent| parent != pos) {
                mask.extend([pos]);
            }
        }
        DomainMemoAnswer::Nodes {
            mask,
            precision: *lhs_precision,
        }
    }

    /// Filters `lhs_domain` directly against `ScreenDomain::Kind` when `lhs` is smaller than the posting list.
    fn try_intersect_mask_kind(&self, lhs_domain: DomainId, kind: KindBits) -> DomainMemoAnswer {
        let Some(Ans::Nodes {
            mask: lhs_mask,
            precision: lhs_precision,
        }) = self.buffers.eval.domain_answers.get(lhs_domain.0)
        else {
            return DomainMemoAnswer::Pending;
        };
        if self.file.complete().kinds != ProjectionCoverage::Complete {
            return DomainMemoAnswer::Pending;
        }
        let positions = &self.file.tree()[kind];
        if positions.is_empty() {
            return DomainMemoAnswer::Nodes {
                mask: WitnessBitMask::default(),
                precision: *lhs_precision,
            };
        }
        if usize::from(lhs_mask.popcount()).saturating_mul(4_usize) > positions.len() {
            return DomainMemoAnswer::Pending;
        }
        let kinds = ElementSlices::from(self.file.tree()).kinds;
        let mut mask = WitnessBitMask::default();
        for pos in NodeSet::from_words(&lhs_mask.words) {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if kinds.get(idx).copied() == Some(kind) {
                mask.extend([pos]);
            }
        }
        DomainMemoAnswer::Nodes {
            mask,
            precision: *lhs_precision,
        }
    }

    /// Filters `lhs_domain` directly against `ScreenDomain::Field` when `lhs` is smaller than the posting list.
    fn try_intersect_mask_field(&self, lhs_domain: DomainId, field: FieldCode) -> DomainMemoAnswer {
        let Some(Ans::Nodes {
            mask: lhs_mask,
            precision: lhs_precision,
        }) = self.buffers.eval.domain_answers.get(lhs_domain.0)
        else {
            return DomainMemoAnswer::Pending;
        };
        if self.file.complete().fields != ProjectionCoverage::Complete {
            return DomainMemoAnswer::Pending;
        }
        let positions = &self.file.tree()[field];
        if positions.is_empty() {
            return DomainMemoAnswer::Nodes {
                mask: WitnessBitMask::default(),
                precision: *lhs_precision,
            };
        }
        if usize::from(lhs_mask.popcount()).saturating_mul(4_usize) > positions.len() {
            return DomainMemoAnswer::Pending;
        }
        let fields = ElementSlices::from(self.file.tree()).fields;
        let mut mask = WitnessBitMask::default();
        for pos in NodeSet::from_words(&lhs_mask.words) {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if fields.get(idx).copied() == Some(field) {
                mask.extend([pos]);
            }
        }
        DomainMemoAnswer::Nodes {
            mask,
            precision: *lhs_precision,
        }
    }

    /// Chooses `(first, second)` evaluation order for `ScreenDomain::Both` using cost and cardinality.
    fn order_both_operands(
        &self,
        program: &WitnessProgram,
        left: DomainId,
        right: DomainId,
        left_is_has_parent: Presence,
        right_is_has_parent: Presence,
    ) -> (DomainId, DomainId) {
        let left_reads_facts =
            program.syntax_only.get(left.0).copied() == Some(SyntaxOnlyFlag::ReadsFacts);
        let right_syntax_only =
            program.syntax_only.get(right.0).copied() == Some(SyntaxOnlyFlag::SyntaxOnly);
        let left_is_same_span =
            matches!(program.domains.get(left.0), Some(ScreenDomain::SameSpan(_)));
        let right_is_same_span = matches!(
            program.domains.get(right.0),
            Some(ScreenDomain::SameSpan(_))
        );
        let left_is_text_scan = matches!(
            program.domains.get(left.0),
            Some(ScreenDomain::TextMatching { .. } | ScreenDomain::NonEmptyText)
        ) || is_pure_text_literals(program, left, Count::from(0_usize))
            == Presence::Present;
        let right_is_text_scan = matches!(
            program.domains.get(right.0),
            Some(ScreenDomain::TextMatching { .. } | ScreenDomain::NonEmptyText)
        ) || is_pure_text_literals(program, right, Count::from(0_usize))
            == Presence::Present;
        let prefer_right_by_card = matches!(
            (
                self.shape_cardinality(program, left),
                self.shape_cardinality(program, right),
            ),
            (DomainCardinality::Known(lc), DomainCardinality::Known(rc))
                if usize::from(rc) < usize::from(lc)
        );
        if (left_is_has_parent == Presence::Present && right_is_has_parent == Presence::Absent)
            || (right_is_has_parent == Presence::Absent
                && ((left_reads_facts && right_syntax_only)
                    || (right_syntax_only && left_is_same_span && !right_is_same_span)
                    || (right_syntax_only && left_is_text_scan && !right_is_text_scan)
                    || prefer_right_by_card))
        {
            (right, left)
        } else {
            (left, right)
        }
    }

    /// Attempts a direct non-materializing intersection of materialized `first` with pending `second`.
    fn try_intersect_pending_second(
        self,
        program: &WitnessProgram,
        first: DomainId,
        second: DomainId,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        match program.domains.get(second.0) {
            Some(ScreenDomain::HasParent) => {
                let value = self.intersect_mask_has_parent(first);
                EvalStep { next: self, value }
            }
            Some(ScreenDomain::Kind(kind)) => {
                let value = self.try_intersect_mask_kind(first, *kind);
                EvalStep { next: self, value }
            }
            Some(ScreenDomain::Field(field)) => {
                let value = self.try_intersect_mask_field(first, *field);
                EvalStep { next: self, value }
            }
            Some(ScreenDomain::TextMatching { pattern, polarity }) => self
                .intersect_mask_text_matching(
                    program,
                    first,
                    PatternCheck {
                        slot: *pattern,
                        polarity: *polarity,
                    },
                ),
            Some(ScreenDomain::NonEmptyText) => {
                let value = self.intersect_mask_non_empty_text(first);
                EvalStep { next: self, value }
            }
            Some(ScreenDomain::SameSpan(inner)) => {
                self.intersect_mask_same_span(program, first, *inner)
            }
            _ => {
                let value = if is_pure_text_literals(program, second, Count::from(0_usize))
                    == Presence::Present
                {
                    self.intersect_mask_text_literals(program, first, second)
                } else {
                    DomainMemoAnswer::Pending
                };
                EvalStep { next: self, value }
            }
        }
    }

    /// Stop at an empty operand in cost order.
    fn eval_both_domain(
        self,
        program: &WitnessProgram,
        left: DomainId,
        right: DomainId,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let left_is_has_parent =
            if matches!(program.domains.get(left.0), Some(ScreenDomain::HasParent)) {
                Presence::Present
            } else {
                Presence::Absent
            };
        let right_is_has_parent =
            if matches!(program.domains.get(right.0), Some(ScreenDomain::HasParent)) {
                Presence::Present
            } else {
                Presence::Absent
            };
        if (left_is_has_parent == Presence::Present || right_is_has_parent == Presence::Present)
            && tree_has_any_parent(self.file.tree()) == NeedMemoAnswer::Empty
        {
            return EvalStep {
                next: self,
                value: Ans::exact(WitnessBitMask::default()),
            };
        }
        let (first, second) = self.order_both_operands(
            program,
            left,
            right,
            left_is_has_parent,
            right_is_has_parent,
        );
        let mut this = self.ensure_domain(program, first);
        if let Some(Ans::Nodes { mask, .. }) = this.buffers.eval.domain_answers.get(first.0) {
            if BitHit::from(mask) == BitHit::Absent {
                return EvalStep {
                    next: this,
                    value: Ans::approx(WitnessBitMask::default()),
                };
            }
            if matches!(
                this.buffers.eval.domain_answers.get(second.0),
                Some(Ans::Pending)
            ) {
                let step = this.try_intersect_pending_second(program, first, second);
                this = step.next;
                if !matches!(step.value, DomainMemoAnswer::Pending) {
                    return EvalStep {
                        next: this,
                        value: step.value,
                    };
                }
            }
        }
        this = this.ensure_domain(program, second);
        let value = match (
            this.buffers.eval.domain_answers.get(first.0),
            this.buffers.eval.domain_answers.get(second.0),
        ) {
            (
                Some(Ans::Nodes {
                    mask: lm,
                    precision: lp,
                }),
                Some(Ans::Nodes {
                    mask: rm,
                    precision: rp,
                }),
            ) => Ans::Nodes {
                mask: lm & rm,
                precision: lp.combine(*rp),
            },
            (Some(Ans::Nodes { mask, .. }), Some(Ans::Unconstrained | Ans::Pending) | None)
            | (Some(Ans::Unconstrained | Ans::Pending) | None, Some(Ans::Nodes { mask, .. })) => {
                Ans::approx(mask.clone())
            }
            (
                Some(Ans::Unconstrained | Ans::Pending) | None,
                Some(Ans::Unconstrained | Ans::Pending) | None,
            ) => Ans::Unconstrained,
        };
        EvalStep { next: this, value }
    }
    /// Combine alternatives without losing unknown coverage.
    fn eval_either_domain(
        self,
        program: &WitnessProgram,
        left: DomainId,
        right: DomainId,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        let this = self
            .ensure_domain(program, left)
            .ensure_domain(program, right);
        let value = match (
            this.buffers.eval.domain_answers.get(left.0),
            this.buffers.eval.domain_answers.get(right.0),
        ) {
            (
                Some(Ans::Nodes {
                    mask: lm,
                    precision: lp,
                }),
                Some(Ans::Nodes {
                    mask: rm,
                    precision: rp,
                }),
            ) => Ans::Nodes {
                mask: lm | rm,
                precision: lp.combine(*rp),
            },
            (Some(Ans::Nodes { .. } | Ans::Unconstrained | Ans::Pending) | None, _) => {
                Ans::Unconstrained
            }
        };
        EvalStep { next: this, value }
    }
    /// Builds an exact domain mask from sorted slice of element positions.
    fn mask_from_positions(ids: &[Position]) -> DomainMemoAnswer {
        let mut mask = ids
            .last()
            .copied()
            .map_or_else(WitnessBitMask::default, WitnessBitMask::with_max_position);
        for &pos in ids {
            mask.extend([pos]);
        }
        DomainMemoAnswer::exact(mask)
    }

    /// Evaluates the set of non-root elements in `self.file`'s tree.
    fn eval_has_parent_domain(&self) -> DomainMemoAnswer {
        let tree = self.file.tree();
        let elem_count = usize::from(FileSummary::from(tree).elements);
        let mut mask = if elem_count == 0_usize {
            WitnessBitMask::default()
        } else {
            WitnessBitMask {
                words: vec![BitWord(0_u64); elem_count.div_ceil(BITS_PER_WORD)],
            }
        };
        for raw in 0_usize..elem_count {
            if let Ok(pos_u32) = u32::try_from(raw) {
                let pos = Position::from(pos_u32);
                if Element::from((tree, pos)).parent != pos {
                    mask.extend([pos]);
                }
            }
        }
        DomainMemoAnswer::exact(mask)
    }

    /// Evaluates a literal `ScreenDomain::Text` domain against the file's projected word table.
    fn eval_text_domain(self, spelling: &PatternText) -> EvalStep<Self, DomainMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let value = if file.complete().words == ProjectionCoverage::Complete
            && (!spelling.0.is_empty()
                || core::str::from_utf8(<&[u8]>::from(file.source())).is_ok())
        {
            match file.words() {
                PositionWords::NotProjected => DomainMemoAnswer::Unconstrained,
                PositionWords::Projected(words) => {
                    match file.find(TextBytes::from(spelling.0.as_bytes())) {
                        TextLookup::Found(word_id) => {
                            if word_id != TextId::from(0_u32)
                                && BitHit::from((&mut buffers.eval.distinct_words, words, word_id))
                                    == BitHit::Absent
                            {
                                DomainMemoAnswer::exact(WitnessBitMask::default())
                            } else {
                                DomainMemoAnswer::exact(WitnessBitMask::positions_of(
                                    &mut buffers.eval.literal_positions,
                                    word_id,
                                    words,
                                ))
                            }
                        }
                        TextLookup::Missing => DomainMemoAnswer::exact(WitnessBitMask::default()),
                    }
                }
            }
        } else {
            DomainMemoAnswer::Unconstrained
        };
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }

    /// Dispatch a domain instruction conservatively.
    fn compute_domain(
        self,
        program: &WitnessProgram,
        domain: &ScreenDomain,
    ) -> EvalStep<Self, DomainMemoAnswer> {
        match domain {
            ScreenDomain::Any => EvalStep {
                next: self,
                value: DomainMemoAnswer::Unconstrained,
            },
            ScreenDomain::Empty => EvalStep {
                next: self,
                value: DomainMemoAnswer::exact(WitnessBitMask::default()),
            },
            ScreenDomain::HasParent => {
                let value = self.eval_has_parent_domain();
                EvalStep { next: self, value }
            }
            ScreenDomain::Kind(kind) => {
                let value = if self.file.complete().kinds == ProjectionCoverage::Complete {
                    Self::mask_from_positions(&self.file.tree()[*kind])
                } else {
                    DomainMemoAnswer::Unconstrained
                };
                EvalStep { next: self, value }
            }
            ScreenDomain::Field(field) => {
                let value = if self.file.complete().fields == ProjectionCoverage::Complete {
                    Self::mask_from_positions(&self.file.tree()[*field])
                } else {
                    DomainMemoAnswer::Unconstrained
                };
                EvalStep { next: self, value }
            }
            ScreenDomain::Text(spelling) => self.eval_text_domain(spelling),
            ScreenDomain::NonEmptyText => {
                let value = self.eval_non_empty_text_domain();
                EvalStep { next: self, value }
            }
            ScreenDomain::TextMatching { pattern, polarity } => self.eval_text_matching_domain(
                program,
                PatternCheck {
                    slot: *pattern,
                    polarity: *polarity,
                },
            ),
            ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. } => {
                let Self {
                    owner,
                    file,
                    buffers,
                } = self;
                let value =
                    <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file))
                        .eval_fact_domain(program, domain, &mut buffers.eval);
                EvalStep {
                    next: Self {
                        owner,
                        file,
                        buffers,
                    },
                    value,
                }
            }
            ScreenDomain::Both { left, right } => self.eval_both_domain(program, *left, *right),
            ScreenDomain::Either { left, right } => self.eval_either_domain(program, *left, *right),
            ScreenDomain::Parents(inner) => {
                self.eval_neighbors(program, *inner, StepDirection::ToParent, ReachMode::Direct)
            }
            ScreenDomain::Children(inner) => {
                self.eval_neighbors(program, *inner, StepDirection::ToChild, ReachMode::Direct)
            }
            ScreenDomain::Ancestors(inner) => self.eval_neighbors(
                program,
                *inner,
                StepDirection::ToParent,
                ReachMode::Transitive,
            ),
            ScreenDomain::Descendants(inner) => self.eval_neighbors(
                program,
                *inner,
                StepDirection::ToChild,
                ReachMode::Transitive,
            ),
            ScreenDomain::SameSpan(inner) => self.eval_same_span_domain(program, *inner),
        }
    }
    /// Check projection coverage before certifying a result.
    fn exact_preconditions_met(&self, plan: &BindingWitnessPlan) -> Presence {
        let complete = self.file.complete();
        let summary = FileSummary::from(self.file.tree());
        let own_equals_whole = match usize::try_from(u32::from(summary.own_end)) {
            Ok(end) => end == usize::from(summary.elements),
            Err(_) => false,
        };
        if own_equals_whole
            && self.file.read_in_part().is_empty()
            && complete.words == ProjectionCoverage::Complete
            && complete.kinds == ProjectionCoverage::Complete
            && matches!(self.file.words(), PositionWords::Projected(_))
            && !plan.roots.is_empty()
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Evaluates the compile-time syntax-only upper bound for `root_idx` without probing any facts.
    fn eval_root_syntax_bound(
        &mut self,
        program: &WitnessProgram,
        root_idx: RootIndex,
    ) -> NeedMemoAnswer {
        let Some(&bound_need) = program.root_syntax_bounds.get(root_idx.0) else {
            return NeedMemoAnswer::MayHold;
        };
        if bound_need == NEED_ANY {
            return NeedMemoAnswer::MayHold;
        }
        WitnessSessionWriter::with(self.owner, self.file, &mut *self.buffers)
            .eval_need(program, bound_need)
            .value
    }

    /// Evaluates `root_idx` syntax-first: checks its syntax-only upper bound before probing facts.
    fn eval_root_syntax_first(
        &mut self,
        program: &WitnessProgram,
        root_idx: RootIndex,
    ) -> NeedMemoAnswer {
        if self.eval_root_syntax_bound(program, root_idx) == NeedMemoAnswer::Empty {
            return NeedMemoAnswer::Empty;
        }
        let Some(&need_id) = program.roots.get(root_idx.0) else {
            return NeedMemoAnswer::MayHold;
        };
        WitnessSessionWriter::with(self.owner, self.file, &mut *self.buffers)
            .eval_need(program, need_id)
            .value
    }

    /// Phase 1 of checks: evaluates compile-time syntax-only upper bounds across all active
    /// bindings before any fact witness is probed, retiring syntax-provably-empty bindings in place.
    fn run_syntax_phase(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) {
        let program = &screens.program;
        let active_len = self.buffers.eval.active_bindings.len();
        let mut write_idx = 0_usize;
        for pos in 0_usize..active_len {
            let Some(&idx_count) = self.buffers.eval.active_bindings.get(pos) else {
                break;
            };
            let idx = usize::from(idx_count);
            let Some(&binding) = bindings.get(idx) else {
                continue;
            };
            let Some(plan) = program.by_binding.get(&binding) else {
                continue;
            };
            let crossing_len = usize::from(plan.crossing_count);
            let all_syntax_empty = if crossing_len > 0_usize {
                plan.roots.len() >= crossing_len
                    && plan.roots.iter().take(crossing_len).all(|&root_idx| {
                        self.eval_root_syntax_bound(program, root_idx) == NeedMemoAnswer::Empty
                    })
            } else {
                plan.roots.iter().all(|&root_idx| {
                    self.eval_root_syntax_bound(program, root_idx) == NeedMemoAnswer::Empty
                })
            };
            if all_syntax_empty {
                let prev_pairs = usize::from(self.buffers.eval.distinct_pairs);
                self.buffers.eval.distinct_pairs = Count::from(prev_pairs.saturating_add(1_usize));
                if let Some(verdict) = verdicts.get_mut(idx) {
                    if crossing_len > 0_usize {
                        let _old = self
                            .buffers
                            .absent
                            .insert(binding, vec![Presence::Absent; crossing_len]);
                        *verdict = Verdict::DeferredEmpty;
                    } else {
                        *verdict = if plan.has_late_reads == Presence::Present {
                            Verdict::DeferredEmpty
                        } else {
                            Verdict::Skip
                        };
                    }
                }
                continue;
            }
            if let Some(slot) = self.buffers.eval.active_bindings.get_mut(write_idx) {
                *slot = idx_count;
            }
            write_idx = write_idx.saturating_add(1_usize);
        }
        self.buffers.eval.active_bindings.truncate(write_idx);
    }
    #[cfg(test)]
    pub(super) fn memoized_need(self, program: &WitnessProgram, id: NeedId) -> NeedMemoAnswer {
        let EvalStep {
            next,
            value: answer,
        } = self.eval_need(program, id);
        let second = next.eval_need(program, id);
        assert_eq!(
            second.value, answer,
            "memoized and first need decisions must agree"
        );
        answer
    }
    /// Materializes `domain_id` and returns whether its bitmask is non-empty.
    fn eval_some_materialized(
        self,
        program: &WitnessProgram,
        domain_id: DomainId,
    ) -> EvalStep<Self, NeedMemoAnswer> {
        let next = self.ensure_domain(program, domain_id);
        let value = if matches!(
            next.buffers.eval.domain_answers.get(domain_id.0),
            Some(DomainMemoAnswer::Nodes { mask, .. }) if BitHit::from(mask) == BitHit::Absent
        ) {
            NeedMemoAnswer::Empty
        } else {
            NeedMemoAnswer::MayHold
        };
        EvalStep { next, value }
    }

    /// Checks whether a literal `ScreenDomain::Text` exists in the file without building `LiteralPosIndex`.
    fn eval_some_text_literal(self, spelling: &PatternText) -> EvalStep<Self, NeedMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let value = if file.complete().words == ProjectionCoverage::Complete
            && (!spelling.0.is_empty()
                || core::str::from_utf8(<&[u8]>::from(file.source())).is_ok())
        {
            match file.words() {
                PositionWords::NotProjected => NeedMemoAnswer::MayHold,
                PositionWords::Projected(words) => {
                    match file.find(TextBytes::from(spelling.0.as_bytes())) {
                        TextLookup::Missing => NeedMemoAnswer::Empty,
                        TextLookup::Found(word_id) => {
                            if word_id == TextId::from(0_u32) {
                                if words.contains(&word_id) {
                                    NeedMemoAnswer::MayHold
                                } else {
                                    NeedMemoAnswer::Empty
                                }
                            } else if BitHit::from((
                                &mut buffers.eval.distinct_words,
                                words,
                                word_id,
                            )) == BitHit::Present
                            {
                                NeedMemoAnswer::MayHold
                            } else {
                                NeedMemoAnswer::Empty
                            }
                        }
                    }
                }
            }
        } else {
            NeedMemoAnswer::MayHold
        };
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }

    /// Checks whether any position has non-empty projected text without building a bitmask.
    fn eval_some_non_empty_text(&self) -> NeedMemoAnswer {
        if self.file.complete().words != ProjectionCoverage::Complete
            || core::str::from_utf8(<&[u8]>::from(self.file.source())).is_err()
        {
            return NeedMemoAnswer::MayHold;
        }
        let PositionWords::Projected(words) = self.file.words() else {
            return NeedMemoAnswer::MayHold;
        };
        let zero = TextId::from(0_u32);
        let empty_id = match self.file.find(TextBytes::from(EMPTY_BYTES)) {
            TextLookup::Found(found) => Some(found),
            TextLookup::Missing => None,
        };
        if words
            .iter()
            .any(|&word| word != zero && Some(word) != empty_id)
        {
            NeedMemoAnswer::MayHold
        } else {
            NeedMemoAnswer::Empty
        }
    }

    /// Checks whether any node in `inner` has at least one neighbor in `direction`.
    fn eval_some_neighbors(
        self,
        program: &WitnessProgram,
        inner: DomainId,
        direction: StepDirection,
    ) -> EvalStep<Self, NeedMemoAnswer> {
        let next = self.ensure_domain(program, inner);
        let value = match next.buffers.eval.domain_answers.get(inner.0) {
            Some(DomainMemoAnswer::Nodes { mask, .. }) => {
                let tree = next.file.tree();
                let has_neighbor = match direction {
                    StepDirection::ToParent => {
                        let parents = ElementSlices::from(tree).parents;
                        NodeSet::from_words(&mask.words).into_iter().any(|pos| {
                            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
                            parents.get(idx).is_some_and(|&parent| parent != pos)
                        })
                    }
                    StepDirection::ToChild => NodeSet::from_words(&mask.words)
                        .into_iter()
                        .any(|pos| !Element::from((tree, pos)).children.is_empty()),
                };
                if has_neighbor {
                    NeedMemoAnswer::MayHold
                } else {
                    NeedMemoAnswer::Empty
                }
            }
            Some(DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending) | None => {
                NeedMemoAnswer::MayHold
            }
        };
        EvalStep { next, value }
    }

    /// Checks non-materializing existence for `TextMatching`, `Fact`, `FactScalar`, or `FactMatching`.
    fn eval_some_fact_or_pattern(
        self,
        program: &WitnessProgram,
        domain_id: DomainId,
        domain: &ScreenDomain,
    ) -> EvalStep<Self, NeedMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let words_session =
            <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file));
        let value = match domain {
            ScreenDomain::TextMatching { pattern, polarity } => {
                words_session.eval_syntax_matches(program, *pattern, *polarity, &mut buffers.eval)
            }
            ScreenDomain::Fact { slot, filter: None } => {
                match words_session.probe_fact_exists(program, *slot, &mut buffers.eval) {
                    FactSlotStatus::Empty => NeedMemoAnswer::Empty,
                    FactSlotStatus::Occupied | FactSlotStatus::Unknown | FactSlotStatus::Unread => {
                        NeedMemoAnswer::MayHold
                    }
                }
            }
            ScreenDomain::FactScalar { slot, column, test } => {
                words_session.eval_fact_column_scalar(program, *slot, *column, *test)
            }
            ScreenDomain::FactMatching {
                slot,
                column,
                pattern,
                polarity,
            } => words_session.evaluate(
                program,
                *slot,
                *column,
                PatternCheck {
                    slot: *pattern,
                    polarity: *polarity,
                },
                &mut buffers.eval,
            ),
            ScreenDomain::Fact {
                filter: Some(_), ..
            } => {
                return Self {
                    owner,
                    file,
                    buffers,
                }
                .eval_some_materialized(program, domain_id);
            }
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::Both { .. }
            | ScreenDomain::Either { .. }
            | ScreenDomain::Parents(_)
            | ScreenDomain::Children(_)
            | ScreenDomain::Ancestors(_)
            | ScreenDomain::Descendants(_)
            | ScreenDomain::SameSpan(_) => NeedMemoAnswer::MayHold,
        };
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }

    /// Returns a direct `NeedMemoAnswer` for trivial or already-memoized domains, or `Pending`.
    fn cached_some_domain(&self, domain_id: DomainId) -> NeedMemoAnswer {
        if domain_id == DOMAIN_ANY {
            return NeedMemoAnswer::MayHold;
        }
        if domain_id == DOMAIN_EMPTY {
            return NeedMemoAnswer::Empty;
        }
        match self.buffers.eval.domain_answers.get(domain_id.0) {
            Some(DomainMemoAnswer::Nodes { mask, .. }) => {
                if BitHit::from(mask) == BitHit::Absent {
                    NeedMemoAnswer::Empty
                } else {
                    NeedMemoAnswer::MayHold
                }
            }
            Some(DomainMemoAnswer::Unconstrained) => NeedMemoAnswer::MayHold,
            Some(DomainMemoAnswer::Pending) | None => NeedMemoAnswer::Pending,
        }
    }

    /// Answers `Need::Some(domain)` without materializing a `WitnessBitMask` when a direct
    /// existence check suffices.
    fn eval_some_domain(
        self,
        program: &WitnessProgram,
        domain_id: DomainId,
    ) -> EvalStep<Self, NeedMemoAnswer> {
        let cached = self.cached_some_domain(domain_id);
        if cached != NeedMemoAnswer::Pending {
            return EvalStep {
                next: self,
                value: cached,
            };
        }
        if matches!(program.edges.get(domain_id.0), Some(Some(_))) {
            return self.eval_some_materialized(program, domain_id);
        }
        let Some(domain) = program.domains.get(domain_id.0) else {
            return EvalStep {
                next: self,
                value: NeedMemoAnswer::MayHold,
            };
        };
        match domain {
            ScreenDomain::Any => EvalStep {
                next: self,
                value: NeedMemoAnswer::MayHold,
            },
            ScreenDomain::Empty => EvalStep {
                next: self,
                value: NeedMemoAnswer::Empty,
            },
            ScreenDomain::HasParent => {
                let value = tree_has_any_parent(self.file.tree());
                EvalStep { next: self, value }
            }
            ScreenDomain::Kind(kind) => {
                let value = if self.file.complete().kinds == ProjectionCoverage::Complete
                    && self.file.tree()[*kind].is_empty()
                {
                    NeedMemoAnswer::Empty
                } else {
                    NeedMemoAnswer::MayHold
                };
                EvalStep { next: self, value }
            }
            ScreenDomain::Field(field) => {
                let value = if self.file.complete().fields == ProjectionCoverage::Complete
                    && self.file.tree()[*field].is_empty()
                {
                    NeedMemoAnswer::Empty
                } else {
                    NeedMemoAnswer::MayHold
                };
                EvalStep { next: self, value }
            }
            ScreenDomain::Text(spelling) => self.eval_some_text_literal(spelling),
            ScreenDomain::NonEmptyText => {
                let value = self.eval_some_non_empty_text();
                EvalStep { next: self, value }
            }
            ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactScalar { .. }
            | ScreenDomain::FactMatching { .. } => {
                self.eval_some_fact_or_pattern(program, domain_id, domain)
            }
            ScreenDomain::Either { left, right } => {
                let EvalStep { next, value } = self.eval_some_domain(program, *left);
                if value == NeedMemoAnswer::MayHold {
                    EvalStep {
                        next,
                        value: NeedMemoAnswer::MayHold,
                    }
                } else {
                    next.eval_some_domain(program, *right)
                }
            }
            ScreenDomain::Parents(inner) | ScreenDomain::Ancestors(inner) => {
                self.eval_some_neighbors(program, *inner, StepDirection::ToParent)
            }
            ScreenDomain::Children(inner) | ScreenDomain::Descendants(inner) => {
                self.eval_some_neighbors(program, *inner, StepDirection::ToChild)
            }
            ScreenDomain::SameSpan(inner) => self.eval_some_domain(program, *inner),
            ScreenDomain::Both { .. } => self.eval_some_materialized(program, domain_id),
        }
    }

    /// Evaluates a compound conjunction, disjunction, or domain-emptiness `Need` expression.
    fn eval_compound_need(
        self,
        program: &WitnessProgram,
        need: &Need,
    ) -> EvalStep<Self, NeedMemoAnswer> {
        match need {
            Need::Some(domain) => self.eval_some_domain(program, *domain),
            Need::Both { left, right } => {
                let EvalStep { next, value } = self.eval_need(program, *left);
                if value == NeedMemoAnswer::Empty {
                    EvalStep {
                        next,
                        value: NeedMemoAnswer::Empty,
                    }
                } else {
                    next.eval_need(program, *right)
                }
            }
            Need::Either { left, right } => {
                let EvalStep { next, value } = self.eval_need(program, *left);
                if value == NeedMemoAnswer::MayHold {
                    EvalStep {
                        next,
                        value: NeedMemoAnswer::MayHold,
                    }
                } else {
                    next.eval_need(program, *right)
                }
            }
            Need::Terms { kind, terms } => {
                let (short, default_ans) = match kind {
                    ConjunctionKind::All => (NeedMemoAnswer::Empty, NeedMemoAnswer::MayHold),
                    ConjunctionKind::Any => (NeedMemoAnswer::MayHold, NeedMemoAnswer::Empty),
                };
                let mut this = self;
                let mut result = default_ans;
                for &term in terms {
                    let step = this.eval_need(program, term);
                    this = step.next;
                    if step.value == short {
                        result = short;
                        break;
                    }
                }
                EvalStep {
                    next: this,
                    value: result,
                }
            }
            Need::Any
            | Need::Empty
            | Need::InvalidPattern(_)
            | Need::PathMatches { .. }
            | Need::SyntaxMatches { .. }
            | Need::SourceBytesMatch { .. }
            | Need::RowExists(_)
            | Need::FactColumnMatches { .. }
            | Need::FactColumnScalar { .. } => EvalStep {
                next: self,
                value: NeedMemoAnswer::MayHold,
            },
        }
    }

    /// Evaluates a direct path, syntax, or fact-table `Need` leaf expression.
    fn eval_evidence_need(
        self,
        program: &WitnessProgram,
        need: &Need,
    ) -> EvalStep<Self, NeedMemoAnswer> {
        let Self {
            owner,
            file,
            buffers,
        } = self;
        let value = match need {
            Need::PathMatches { pattern, polarity } => {
                let path: &str = file.path().into();
                match owner.words().patterns().match_bytes_direct(
                    program,
                    *pattern,
                    TextBytes::from(path.as_bytes()),
                    *polarity,
                ) {
                    PatternMatch::Matches | PatternMatch::Unknown => NeedMemoAnswer::MayHold,
                    PatternMatch::Misses => NeedMemoAnswer::Empty,
                }
            }
            Need::SyntaxMatches { pattern, polarity } => {
                <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file))
                    .eval_syntax_matches(program, *pattern, *polarity, &mut buffers.eval)
            }
            Need::SourceBytesMatch { pattern } => {
                match owner.words().patterns().match_bytes_direct(
                    program,
                    *pattern,
                    TextBytes::from(<&[u8]>::from(file.source())),
                    Polarity::Positive,
                ) {
                    PatternMatch::Matches | PatternMatch::Unknown => NeedMemoAnswer::MayHold,
                    PatternMatch::Misses => NeedMemoAnswer::Empty,
                }
            }
            Need::RowExists(slot) => {
                match <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file))
                    .probe_fact_exists(program, *slot, &mut buffers.eval)
                {
                    FactSlotStatus::Empty => NeedMemoAnswer::Empty,
                    FactSlotStatus::Occupied | FactSlotStatus::Unknown | FactSlotStatus::Unread => {
                        NeedMemoAnswer::MayHold
                    }
                }
            }
            Need::FactColumnMatches {
                slot,
                column,
                pattern,
                polarity,
            } => <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file))
                .evaluate(
                    program,
                    *slot,
                    *column,
                    PatternCheck {
                        slot: *pattern,
                        polarity: *polarity,
                    },
                    &mut buffers.eval,
                ),
            Need::FactColumnScalar { slot, column, test } => {
                <Owner::Words as FactWordsServicePort>::Session::from((owner.words(), file))
                    .eval_fact_column_scalar(program, *slot, *column, *test)
            }
            Need::Any
            | Need::Empty
            | Need::InvalidPattern(_)
            | Need::Some(_)
            | Need::Both { .. }
            | Need::Either { .. }
            | Need::Terms { .. } => NeedMemoAnswer::MayHold,
        };
        EvalStep {
            next: Self {
                owner,
                file,
                buffers,
            },
            value,
        }
    }

    /// Memoize a need without excluding unresolved evidence.
    fn eval_need(self, program: &WitnessProgram, id: NeedId) -> EvalStep<Self, NeedMemoAnswer> {
        if id == NEED_ANY {
            return EvalStep {
                next: self,
                value: NeedMemoAnswer::MayHold,
            };
        }
        if id == NEED_EMPTY {
            return EvalStep {
                next: self,
                value: NeedMemoAnswer::Empty,
            };
        }
        if let Some(&cached) = self.buffers.eval.need_answers.get(id.0)
            && cached != NeedMemoAnswer::Pending
        {
            return EvalStep {
                next: self,
                value: cached,
            };
        }
        let Some(need) = program.needs.get(id.0) else {
            return EvalStep {
                next: self,
                value: NeedMemoAnswer::MayHold,
            };
        };
        let EvalStep { next, value } = match need {
            Need::Any | Need::InvalidPattern(_) => EvalStep {
                next: self,
                value: NeedMemoAnswer::MayHold,
            },
            Need::Empty => EvalStep {
                next: self,
                value: NeedMemoAnswer::Empty,
            },
            Need::Some(_) | Need::Both { .. } | Need::Either { .. } | Need::Terms { .. } => {
                self.eval_compound_need(program, need)
            }
            Need::PathMatches { .. }
            | Need::SyntaxMatches { .. }
            | Need::SourceBytesMatch { .. }
            | Need::RowExists(_)
            | Need::FactColumnMatches { .. }
            | Need::FactColumnScalar { .. } => self.eval_evidence_need(program, need),
        };
        if let Some(entry) = next.buffers.eval.need_answers.get_mut(id.0) {
            *entry = value;
        }
        EvalStep { next, value }
    }

    /// Recognize a disjunction suitable for the literal index.
    fn collect_pure_text_literal_ids(
        &self,
        program: &WitnessProgram,
        id: DomainId,
        out: &mut LiteralIdSet,
    ) {
        collect_pure_text_literal_ids_from_file(self.file, program, id, out);
    }

    /// Check whether an edge endpoint has the requested word.
    fn filter_direct_edge_text_literals(
        &self,
        program: &WitnessProgram,
        edge: WitnessEdge,
        candidates: &WitnessBitMask,
        cand_prec: DomainPrecision,
    ) -> Option<DomainMemoAnswer> {
        if self.file.complete().words != ProjectionCoverage::Complete {
            return None;
        }
        let PositionWords::Projected(words) = self.file.words() else {
            return None;
        };
        let mut targets = LiteralIdSet::empty();
        self.collect_pure_text_literal_ids(program, edge.targets, &mut targets);
        if targets.is_empty() == Presence::Present {
            return Some(DomainMemoAnswer::Nodes {
                mask: WitnessBitMask::default(),
                precision: cand_prec,
            });
        }
        let tree = self.file.tree();
        let mut out = WitnessBitMask::default();
        match edge.direction {
            StepDirection::ToChild => {
                for pos in NodeSet::from_words(&candidates.words) {
                    if Element::from((tree, pos))
                        .children
                        .iter()
                        .copied()
                        .any(|child| {
                            let idx = usize::try_from(u32::from(child)).unwrap_or(usize::MAX);
                            words
                                .get(idx)
                                .is_some_and(|&word| targets.contains(word) == Presence::Present)
                        })
                    {
                        out.extend([pos]);
                    }
                }
            }
            StepDirection::ToParent => {
                for pos in NodeSet::from_words(&candidates.words) {
                    let parent = Element::from((tree, pos)).parent;
                    if parent != pos {
                        let idx = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
                        if words
                            .get(idx)
                            .is_some_and(|&word| targets.contains(word) == Presence::Present)
                        {
                            out.extend([pos]);
                        }
                    }
                }
            }
        }
        Some(DomainMemoAnswer::Nodes {
            mask: out,
            precision: cand_prec,
        })
    }
}

impl<I: Instruments, G: ProbeServicePort, M: FactWordsServicePort> WitnessRunServicePort
    for WitnessRunService<WitnessRunPolicies<I, G, M>>
{
    type Recorder = I;
    type Words = M;
    fn instruments(&self) -> &I {
        &self.policies.instruments
    }
    fn words(&self) -> &M {
        &self.policies.words
    }
    type Session<'a, F>
        = WitnessSessionWriter<'a, Self, F>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}

impl<I: Instruments, G: ProbeServicePort, M: FactWordsServicePort, F: ScreenFileServicePort>
    WitnessEvaluationServicePort
    for WitnessSessionWriter<'_, WitnessRunService<WitnessRunPolicies<I, G, M>>, F>
{
    fn evaluate_cut_binding(
        &mut self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
    ) -> CutBindingOutcome {
        let program = &screens.program;
        let crossing_len = usize::from(plan.crossing_count);
        let mut absent_mask = vec![Presence::Present; crossing_len];
        let mut alive_roots = 0_usize;
        for (idx, &root_idx) in plan.roots.iter().enumerate() {
            if self.eval_root_syntax_first(program, root_idx) == NeedMemoAnswer::Empty {
                if let Some(slot) = absent_mask.get_mut(idx) {
                    *slot = Presence::Absent;
                }
            } else {
                alive_roots = alive_roots.saturating_add(1_usize);
            }
        }
        for domain_root in &plan.domain_roots {
            let place = FrontierPlace {
                rule: plan.rule,
                input: domain_root.input,
            };
            if self.file.projection_domain(binding, place) == DomainDemand::Needed
                && self.eval_root_syntax_first(program, domain_root.root) == NeedMemoAnswer::Empty
                && let Some(slot) = absent_mask.get_mut(usize::from(domain_root.input))
            {
                *slot = Presence::Absent;
            }
        }
        let any_absent = absent_mask.contains(&Presence::Absent);
        let all_absent =
            !absent_mask.is_empty() && absent_mask.iter().all(|&item| item == Presence::Absent);
        let verdict = if all_absent {
            let _old = self.buffers.absent.insert(binding, absent_mask);
            CutVerdict::DeferredEmpty
        } else if any_absent {
            let _old = self.buffers.absent.insert(binding, absent_mask);
            CutVerdict::Absent
        } else {
            CutVerdict::Run
        };
        CutBindingOutcome {
            verdict,
            alive_roots: Count::from(alive_roots),
        }
    }
    fn certify_exact_nodes(
        &mut self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
    ) -> Presence {
        let program = &screens.program;
        let prog_state = program;
        let start = usize::from(self.buffers.exact_masks_len);
        let mut cursor = start;
        for root_idx in &plan.roots {
            let Ok(cert_pos) = prog_state
                .exact
                .binary_search_by_key(root_idx, |cert| cert.root)
            else {
                return Presence::Absent;
            };
            let Some(cert) = prog_state.exact.get(cert_pos) else {
                return Presence::Absent;
            };
            if WitnessSessionWriter::with(self.owner, self.file, &mut *self.buffers)
                .eval_need(program, cert.guard)
                .value
                != NeedMemoAnswer::Empty
            {
                return Presence::Absent;
            }
            let all_facts_known =
                cert.facts.iter().all(|&slot| {
                    prog_state
                        .facts
                        .get(slot.0)
                        .is_some_and(|fact| !self.file.read_in_part().contains(&fact.relation))
                        && M::Session::from((&self.owner.policies.words, self.file))
                            .probe_fact_exists(program, slot, &mut self.buffers.eval)
                            != FactSlotStatus::Unknown
                });
            if !all_facts_known {
                return Presence::Absent;
            }
            let _done = WitnessSessionWriter::with(self.owner, self.file, &mut *self.buffers)
                .ensure_domain(program, cert.nodes);
            match self.buffers.eval.domain_answers.get(cert.nodes.0) {
                Some(DomainMemoAnswer::Nodes {
                    mask,
                    precision: DomainPrecision::Exact,
                }) => {
                    if let Some(slot) = self.buffers.exact_masks.get_mut(cursor) {
                        slot.clone_from(mask);
                    } else {
                        self.buffers.exact_masks.push(mask.clone());
                    }
                    cursor = cursor.saturating_add(1_usize);
                }
                Some(
                    DomainMemoAnswer::Nodes {
                        precision: DomainPrecision::Approximate,
                        ..
                    }
                    | DomainMemoAnswer::Unconstrained
                    | DomainMemoAnswer::Pending,
                )
                | None => {
                    return Presence::Absent;
                }
            }
        }
        self.buffers.exact_masks_len = Count::from(cursor);
        let _old = self.buffers.exact.insert(
            binding,
            ExactMaskRange {
                start: Count::from(start),
                end: Count::from(cursor),
            },
        );
        Presence::Present
    }
    fn evaluate_uncut_roots(
        &mut self,
        screens: &Screens,
        plan: &BindingWitnessPlan,
    ) -> UncutRootOutcome {
        let program = &screens.program;
        let mut alive_roots = 0_usize;
        for &root_idx in &plan.roots {
            let is_empty = self.eval_root_syntax_first(program, root_idx) == NeedMemoAnswer::Empty;
            if !is_empty {
                alive_roots = alive_roots.saturating_add(1_usize);
            }
        }
        UncutRootOutcome {
            all_empty: if alive_roots == 0_usize {
                Presence::Present
            } else {
                Presence::Absent
            },
            alive_roots: Count::from(alive_roots),
        }
    }
    fn try_certify_exact(
        &mut self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
    ) -> Presence {
        if self.exact_preconditions_met(plan) == Presence::Absent {
            return Presence::Absent;
        }
        let exact_start = self
            .owner
            .policies
            .instruments
            .enter(ScreenPoint::ChecksExact.into());
        let certified = self.certify_exact_nodes(screens, binding, plan);
        let certified_count = u64::from(certified == Presence::Present);
        self.owner.policies.instruments.leave(
            exact_start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(certified_count),
            }],
        );
        certified
    }
    fn run_checks_pass(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) -> Count {
        self.reset_checks_scratch(screens);
        let prog_state = &screens.program;
        let mut survivors = usize::from(
            G::Session::from((&self.owner.policies.guards, self.file, &mut *self.buffers))
                .resolve(screens, bindings, verdicts),
        );
        let mut alive_roots = 0_usize;

        let witness_start = self
            .owner
            .policies
            .instruments
            .enter(ScreenPoint::ChecksWitness.into());
        self.run_syntax_phase(screens, bindings, verdicts);
        let active_len = self.buffers.eval.active_bindings.len();
        for pos in 0_usize..active_len {
            let Some(&idx_count) = self.buffers.eval.active_bindings.get(pos) else {
                break;
            };
            let idx = usize::from(idx_count);
            let Some(&binding) = bindings.get(idx) else {
                continue;
            };
            let Some(plan) = prog_state.by_binding.get(&binding) else {
                continue;
            };
            let Some(verdict) = verdicts.get_mut(idx) else {
                continue;
            };
            let prev_pairs = usize::from(self.buffers.eval.distinct_pairs);
            self.buffers.eval.distinct_pairs = Count::from(prev_pairs.saturating_add(1_usize));

            if usize::from(plan.crossing_count) > 0_usize {
                let outcome = self.evaluate_cut_binding(screens, binding, plan);
                alive_roots = alive_roots.saturating_add(usize::from(outcome.alive_roots));
                *verdict = match outcome.verdict {
                    CutVerdict::DeferredEmpty => Verdict::DeferredEmpty,
                    CutVerdict::Absent => Verdict::Absent,
                    CutVerdict::Run => Verdict::Run,
                };
                if outcome.verdict == CutVerdict::Run {
                    survivors = survivors.saturating_add(1_usize);
                }
                continue;
            }

            let outcome = self.evaluate_uncut_roots(screens, plan);
            alive_roots = alive_roots.saturating_add(usize::from(outcome.alive_roots));
            if outcome.all_empty == Presence::Present {
                *verdict = if plan.has_late_reads == Presence::Present {
                    Verdict::DeferredEmpty
                } else {
                    Verdict::Skip
                };
                continue;
            }

            if self.try_certify_exact(screens, binding, plan) == Presence::Present {
                *verdict = Verdict::ExactCandidate;
            } else {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
            }
        }
        self.owner.policies.instruments.leave(
            witness_start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(alive_roots).unwrap_or(u64::MAX)),
            }],
        );
        Count::from(survivors)
    }
    fn reset_checks_scratch(&mut self, screens: &Screens) {
        let prog_state = &screens.program;
        self.buffers.absent.clear();
        self.buffers.exact.clear();
        self.buffers.exact_masks_len = Count::from(0_usize);
        self.buffers.eval.reset_file(
            Count::from(prog_state.needs.len()),
            Count::from(prog_state.domains.len()),
            Count::from(prog_state.facts.len()),
        );
    }
}
impl<I: Instruments, G: ProbeServicePort, M: FactWordsServicePort, F: ScreenFileServicePort>
    WitnessRunSessionServicePort
    for WitnessSessionWriter<'_, WitnessRunService<WitnessRunPolicies<I, G, M>>, F>
{
    fn checks(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]) {
        let start = self
            .owner
            .policies
            .instruments
            .enter(ScreenPoint::ScreenChecks.into());
        let not_skipped_before = verdicts
            .iter()
            .take(bindings.len())
            .filter(|&&verdict| verdict != Verdict::Skip)
            .count();
        let survivors = self.run_checks_pass(screens, bindings, verdicts);
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Run => ScreenOutcome::Run,
                Verdict::Absent => ScreenOutcome::Absent,
                Verdict::Skip => ScreenOutcome::Skip,
                Verdict::ExactCandidate => ScreenOutcome::ExactCandidate,
                Verdict::DeferredEmpty => ScreenOutcome::DeferredEmpty,
            };
            self.owner
                .policies
                .instruments
                .outcome(ScreenPoint::ScreenChecks.into(), outcome.into());
        }
        let counts = [
            MeasurementCount {
                name: ScreenCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(not_skipped_before).unwrap_or(u64::MAX)),
            },
            MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(usize::from(survivors)).unwrap_or(u64::MAX)),
            },
        ];
        self.owner.policies.instruments.leave(start, &counts);
    }
}
impl Default for TaggedSlot {
    fn default() -> Self {
        Self {
            scope: ScopeTag(UNSUPPORTED_SCOPE),
            predicate: PredicateTag(0_u32),
            subject: TextId::from(0_u32),
            outcome: SlotVerdict::Misses,
        }
    }
}

impl Iterator for RemainingWords<'_> {
    type Item = TextId;
    fn next(&mut self) -> Option<TextId> {
        let mut idx = usize::from(self.scan.cursor);
        while let Some(&word) = self.column.get(idx) {
            idx = idx.saturating_add(1_usize);
            let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
            let block = raw / BITS_PER_WORD;
            if self.scan.seen.len() <= block {
                self.scan.seen.resize(block + 1_usize, BitWord(0_u64));
            }
            let bit = 1_u64 << (raw % BITS_PER_WORD);
            if let Some(entry) = self.scan.seen.get_mut(block)
                && (entry.0 & bit) == 0_u64
            {
                entry.0 |= bit;
                self.scan.unique.push(word);
                self.scan.cursor = Count::from(idx);
                return Some(word);
            }
        }
        self.scan.cursor = Count::from(idx);
        None
    }
}

impl From<(&mut DistinctWordScan, &[TextId], TextId)> for BitHit {
    fn from((scan, column, target): (&mut DistinctWordScan, &[TextId], TextId)) -> Self {
        let raw = usize::try_from(u32::from(target)).unwrap_or(0_usize);
        if scan
            .seen
            .get(raw / BITS_PER_WORD)
            .is_some_and(|word| (word.0 & (1_u64 << (raw % BITS_PER_WORD))) != 0_u64)
        {
            return BitHit::Present;
        }
        for next_word in (RemainingWords { scan, column }) {
            if next_word == target {
                return BitHit::Present;
            }
        }
        BitHit::Absent
    }
}
