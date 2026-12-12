// ignore: idiomatic.arch/file-length - Cohesive per-file witness evaluator combining domain/need evaluation, bitset/cache primitives, and WitnessRunService after schema-shape and types-shape consolidation.
//! Per-file witness evaluator, bitset/cache primitives, and `WitnessRunService`.

use super::constants::{
    BITS_PER_WORD, LITERAL_LIST_END, PREDICATE_HASH_MUL, SCOPE_HASH_MUL, TAG_CACHE_MASK,
    TAG_CACHE_SLOTS, UNSUPPORTED_SCOPE,
};
use super::interface::WitnessRun;
use super::types::{
    BitHit, BitWord, DistinctWordScan, DomainMemoAnswer, DomainPrecision, FactSlotStatus,
    LazyFactIndex, LazyFactWordCache, LiteralPosIndex, NeedMemoAnswer, PosLink, PredicateTag,
    PreparedTagProbe, SlotVerdict, TagSlotTable, TaggedSlot, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, ConjunctionKind, DOMAIN_ANY, DOMAIN_EMPTY, DomainId, NEED_ANY, NEED_EMPTY,
    NeedId, ReachMode, RootIndex, ScopeTag, ScreenDomain, ScreenNeed, StepDirection,
    SyntaxOnlyFlag, WitnessEdge, WitnessProgram,
};
use crate::screen::concepts::fact_words::service::eval_fact_column_need;
use crate::screen::concepts::patterns::service::match_bytes_direct;
use crate::screen::concepts::patterns::types::{CompiledOutcome, PatternMatch};
use crate::screen::concepts::probe::service::{
    CompiledWordMatcher, PatternCheck, eval_fact_column_scalar, eval_fact_domain,
    eval_syntax_matches, for_each_position, match_compiled_word_in_cache, probe_fact_exists,
};
use crate::screen::constants::EMPTY_BYTES;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    DomainDemand, ParseRecovery, PositionWords, ProjectionCoverage, ScreenCount, ScreenOutcome,
    ScreenPoint, ScreenScratch, Screens, Verdict,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_operators::FrontierPlace;
use ryo_plan::BindingNumber;
use ryo_symbols::{TextBytes, TextId, TextLookup};
use ryo_table::{Count, Position};
use ryo_tree::{Presence, TreeRead as _};

impl WitnessBitMask {
    /// Marks `position` present in the bitset.
    pub(crate) fn insert_position(&mut self, position: Position) {
        let raw = usize::try_from(u32::from(position)).unwrap_or(0_usize);
        let word_idx = raw / BITS_PER_WORD;
        if self.words.len() <= word_idx {
            self.words.resize(word_idx + 1_usize, BitWord(0_u64));
        }
        if let Some(word) = self.words.get_mut(word_idx) {
            word.0 |= 1_u64 << (raw % BITS_PER_WORD);
        }
    }

    /// Tests whether `position` is set in the bitset.
    #[must_use = "Inspect containment to test membership in a witness node set."]
    pub(crate) fn contains_position(&self, position: Position) -> BitHit {
        let raw = usize::try_from(u32::from(position)).unwrap_or(0_usize);
        let hit = self
            .words
            .get(raw / BITS_PER_WORD)
            .is_some_and(|word| (word.0 & (1_u64 << (raw % BITS_PER_WORD))) != 0_u64);
        if hit { BitHit::Present } else { BitHit::Absent }
    }

    /// Reports whether any position is set in the bitset.
    #[must_use = "Check occupancy to decide whether a witness domain is empty."]
    pub(crate) fn has_any(&self) -> BitHit {
        if self.words.iter().any(|word| word.0 != 0_u64) {
            BitHit::Present
        } else {
            BitHit::Absent
        }
    }

    /// Counts the number of set positions in the bitset.
    #[must_use = "Compare popcounts to choose the cheaper direction for lazy neighbor checks."]
    pub(crate) fn popcount(&self) -> Count {
        Count::from(self.words.iter().fold(0_usize, |acc, word| {
            acc.saturating_add(usize::try_from(word.0.count_ones()).unwrap_or(0_usize))
        }))
    }

    /// Pre-allocates zeroed bitset words up to `max_pos` inclusive.
    #[must_use = "Fill the pre-sized WitnessBitMask with node positions."]
    pub(crate) fn with_max_position(max_pos: Position) -> Self {
        let raw = usize::try_from(u32::from(max_pos)).unwrap_or(0_usize);
        Self {
            words: vec![BitWord(0_u64); (raw / BITS_PER_WORD).saturating_add(1_usize)],
        }
    }

    /// Computes the intersection of two bitsets.
    #[must_use = "Use the intersected WitnessBitMask as the result of Domain::Both."]
    pub(crate) fn intersect(&self, other: &Self) -> Self {
        Self {
            words: self
                .words
                .iter()
                .zip(&other.words)
                .map(|(lhs, rhs)| BitWord(lhs.0 & rhs.0))
                .collect(),
        }
    }

    /// Computes the union of two bitsets.
    #[must_use = "Use the unioned WitnessBitMask as the result of Domain::Either."]
    pub(crate) fn unite(&self, other: &Self) -> Self {
        let len = self.words.len().max(other.words.len());
        let words = (0_usize..len)
            .map(|idx| {
                BitWord(
                    self.words.get(idx).copied().unwrap_or_default().0
                        | other.words.get(idx).copied().unwrap_or_default().0,
                )
            })
            .collect();
        Self { words }
    }
}

impl LazyFactIndex {
    /// Drops all cached value-to-position maps at a file boundary.
    pub(crate) fn clear(&mut self) {
        self.columns.clear();
    }

    /// Drops cached column maps and shrinks the outer map when it grew past the soft cap.
    pub(crate) fn clear_and_shrink(&mut self) {
        self.columns.clear();
        if self.columns.capacity() > super::constants::SOFT_CAP_FACT_COLUMNS {
            self.columns
                .shrink_to(super::constants::SOFT_CAP_FACT_COLUMNS);
        }
    }
}

impl LazyFactWordCache {
    /// Drops all per-column distinct word caches at a file boundary while keeping scratch capacity.
    pub(crate) fn clear(&mut self) {
        self.columns.clear();
        self.unique_scratch.clear();
    }

    /// Clears per-column distinct word caches and shrinks oversized scratch buffers to soft caps.
    pub(crate) fn clear_and_shrink(&mut self) {
        self.clear();
        if self.seen.capacity() > super::constants::SOFT_CAP_DISTINCT_SEEN_WORDS {
            self.seen
                .shrink_to(super::constants::SOFT_CAP_DISTINCT_SEEN_WORDS);
        }
        if self.unique_scratch.capacity() > super::constants::SOFT_CAP_DISTINCT_UNIQUE {
            self.unique_scratch
                .shrink_to(super::constants::SOFT_CAP_DISTINCT_UNIQUE);
        }
    }
}

impl LiteralPosIndex {
    /// Clears the inverted index and resets the last-file delta at a file boundary.
    pub(crate) fn clear(&mut self) {
        self.heads.clear();
        self.previous.clear();
        self.scanned_delta = Count::from(0_usize);
    }

    /// Clears the inverted index and shrinks oversized buffers back to soft caps.
    pub(crate) fn clear_and_shrink(&mut self) {
        self.clear();
        if self.heads.capacity() > super::constants::SOFT_CAP_LITERAL_HEADS {
            self.heads
                .shrink_to(super::constants::SOFT_CAP_LITERAL_HEADS);
        }
        if self.previous.capacity() > super::constants::SOFT_CAP_LITERAL_PREVIOUS {
            self.previous
                .shrink_to(super::constants::SOFT_CAP_LITERAL_PREVIOUS);
        }
    }

    /// Indexes any unindexed tail of `words` (skipping sentinel `TextId(0)` internal AST positions)
    /// and returns all tree positions holding `target`.
    #[must_use = "Use the returned WitnessBitMask as the positions matching this literal."]
    pub(crate) fn positions_of(&mut self, target: TextId, words: &[TextId]) -> WitnessBitMask {
        let end = PosLink(LITERAL_LIST_END);
        let zero = TextId::from(0_u32);
        if target == zero {
            let mut mask = WitnessBitMask::default();
            for (idx, &word) in words.iter().enumerate() {
                if word == zero
                    && let Ok(pos_u32) = u32::try_from(idx)
                {
                    mask.insert_position(Position::from(pos_u32));
                }
            }
            return mask;
        }
        let already = self.previous.len();
        if let Some(tail) = words.get(already..) {
            self.previous.reserve(tail.len());
            for &word in tail {
                if word == zero {
                    self.previous.push(end);
                    continue;
                }
                let pos_u32 = u32::try_from(self.previous.len()).unwrap_or(LITERAL_LIST_END);
                let prev = self.heads.insert(word, PosLink(pos_u32)).unwrap_or(end);
                self.previous.push(prev);
            }
            let added = self.previous.len().saturating_sub(already);
            self.scanned_delta = Count::from(usize::from(self.scanned_delta).saturating_add(added));
        }
        let mut mask = WitnessBitMask::default();
        let mut cursor = self.heads.get(&target).copied().unwrap_or(end);
        while cursor != end {
            mask.insert_position(Position::from(cursor.0));
            let next_idx = usize::try_from(cursor.0).unwrap_or(usize::MAX);
            cursor = self.previous.get(next_idx).copied().unwrap_or(end);
        }
        mask
    }
}

impl DistinctWordScan {
    /// Resets the distinct-word scan for a new file while keeping allocated capacity.
    pub(crate) fn clear(&mut self) {
        for word in self.unique.drain(..) {
            let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
            if let Some(slot) = self.seen.get_mut(raw / BITS_PER_WORD) {
                slot.0 = 0_u64;
            }
        }
        self.cursor = Count::from(0_usize);
    }

    /// Resets the distinct-word scan and shrinks oversized buffers back to soft caps.
    pub(crate) fn clear_and_shrink(&mut self) {
        self.clear();
        if self.unique.capacity() > super::constants::SOFT_CAP_DISTINCT_UNIQUE {
            self.unique
                .shrink_to(super::constants::SOFT_CAP_DISTINCT_UNIQUE);
        }
        if self.seen.capacity() > super::constants::SOFT_CAP_DISTINCT_SEEN_WORDS {
            self.seen.clear();
            self.seen
                .shrink_to(super::constants::SOFT_CAP_DISTINCT_SEEN_WORDS);
        }
    }

    /// Advances the scan until the next unseen `TextId` is discovered.
    pub(crate) fn next_distinct(&mut self, column: &[TextId]) -> Option<TextId> {
        let mut idx = usize::from(self.cursor);
        while let Some(&word) = column.get(idx) {
            idx = idx.saturating_add(1_usize);
            let raw = usize::try_from(u32::from(word)).unwrap_or(0_usize);
            let block = raw / BITS_PER_WORD;
            if self.seen.len() <= block {
                self.seen.resize(block + 1_usize, BitWord(0_u64));
            }
            let bit = 1_u64 << (raw % BITS_PER_WORD);
            if let Some(entry) = self.seen.get_mut(block)
                && (entry.0 & bit) == 0_u64
            {
                entry.0 |= bit;
                self.unique.push(word);
                self.cursor = Count::from(idx);
                return Some(word);
            }
        }
        self.cursor = Count::from(idx);
        None
    }

    /// Tests whether `target` appears anywhere in `column`, scanning lazily on demand.
    #[must_use = "Inspect BitHit to determine whether the word occurs in this file."]
    pub(crate) fn contains_word(&mut self, column: &[TextId], target: TextId) -> BitHit {
        let raw = usize::try_from(u32::from(target)).unwrap_or(0_usize);
        if self
            .seen
            .get(raw / BITS_PER_WORD)
            .is_some_and(|word| (word.0 & (1_u64 << (raw % BITS_PER_WORD))) != 0_u64)
        {
            return BitHit::Present;
        }
        while let Some(next_word) = self.next_distinct(column) {
            if next_word == target {
                return BitHit::Present;
            }
        }
        BitHit::Absent
    }
}

impl DomainPrecision {
    /// Combines two precisions; the result is `Exact` only when both operands are `Exact`.
    #[must_use = "Propagate the combined DomainPrecision to guard exact certification."]
    pub(crate) const fn combine(self, other: Self) -> Self {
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
    pub(crate) fn reset_file(&mut self, need_count: Count, domain_count: Count, fact_count: Count) {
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

    /// Releases per-file witness indexes and bitsets immediately after file evaluation, shrinking
    /// only buffers that grew past soft caps while preserving `tag_cache` across files.
    pub(crate) fn end_file_and_shrink(&mut self) {
        self.fact_index.clear_and_shrink();
        self.fact_words.clear_and_shrink();
        self.literal_positions.clear_and_shrink();
        self.distinct_words.clear_and_shrink();
        self.domain_answers.clear();
        self.active_bindings.clear();
        if self.active_bindings.capacity() > super::constants::SOFT_CAP_ACTIVE_BINDINGS {
            self.active_bindings
                .shrink_to(super::constants::SOFT_CAP_ACTIVE_BINDINGS);
        }
    }
}

impl TagSlotTable {
    /// Precomputes the scope/predicate hash prefix and ensures slot storage is allocated once
    /// ahead of a word-matching loop.
    #[must_use = "Pass the PreparedTagProbe into TagSlotTable::probe_prepared inside word loops."]
    pub(crate) fn prepare(&mut self, scope: ScopeTag, predicate: Count) -> PreparedTagProbe {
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
        if self.slots.is_empty() {
            self.slots.resize(TAG_CACHE_SLOTS, TaggedSlot::default());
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

    /// Probes the cache using a precomputed [`PreparedTagProbe`], skipping per-word hash mixing
    /// and allocation checks.
    #[must_use = "Inspect the SlotVerdict to decide whether the word matched."]
    pub(crate) fn probe_prepared(
        &mut self,
        prepared: PreparedTagProbe,
        subject: TextId,
        compute: impl FnOnce() -> Option<SlotVerdict>,
    ) -> Option<SlotVerdict> {
        let Some(pred_tag) = prepared.predicate else {
            return compute();
        };
        let subject_usize = usize::try_from(u32::from(subject)).unwrap_or(0_usize);
        let slot_idx = (usize::from(prepared.base_hash) ^ subject_usize) & TAG_CACHE_MASK;
        let Some(entry) = self.slots.get_mut(slot_idx) else {
            return compute();
        };
        if entry.scope == prepared.scope && entry.predicate == pred_tag && entry.subject == subject
        {
            return Some(entry.outcome);
        }
        let computed = compute()?;
        *entry = TaggedSlot {
            scope: prepared.scope,
            predicate: pred_tag,
            subject,
            outcome: computed,
        };
        Some(computed)
    }

    /// Looks up or computes the pattern verdict for `(scope, predicate, subject)`, never caching
    /// `None` (`Unknown`) outcomes.
    #[cfg(test)]
    #[must_use = "Inspect the SlotVerdict to decide whether the word matched."]
    pub(crate) fn probe(
        &mut self,
        scope: ScopeTag,
        predicate: Count,
        subject: TextId,
        compute: impl FnOnce() -> Option<SlotVerdict>,
    ) -> Option<SlotVerdict> {
        let prepared = self.prepare(scope, predicate);
        self.probe_prepared(prepared, subject, compute)
    }
}

/// Filters `candidates` by direct neighbor membership against `targets` using cardinality-guided direction.
fn filter_edge_candidates<T>(
    tree: &T,
    edge: WitnessEdge,
    candidates: &WitnessBitMask,
    targets: &DomainMemoAnswer,
) -> WitnessBitMask
where
    T: ryo_tree::TreeRead,
{
    use DomainMemoAnswer as Ans;
    let mut out = WitnessBitMask::default();
    match (edge.direction, edge.reach, targets) {
        (StepDirection::ToChild, ReachMode::Direct, Ans::Nodes { mask: set, .. }) => {
            if usize::from(set.popcount())
                <= usize::from(candidates.popcount()).saturating_mul(2_usize)
            {
                for_each_position(set, |target_pos| {
                    let parent = tree.parent_of(target_pos);
                    if parent != target_pos
                        && candidates.contains_position(parent) == BitHit::Present
                    {
                        out.insert_position(parent);
                    }
                });
            } else {
                for_each_position(candidates, |pos| {
                    if tree
                        .children_of(pos)
                        .iter()
                        .copied()
                        .any(|child| set.contains_position(child) == BitHit::Present)
                    {
                        out.insert_position(pos);
                    }
                });
            }
        }
        (StepDirection::ToParent, ReachMode::Direct, Ans::Nodes { mask: set, .. }) => {
            if usize::from(set.popcount()).saturating_mul(4_usize)
                < usize::from(candidates.popcount())
            {
                for_each_position(set, |target_pos| {
                    for &child in tree.children_of(target_pos) {
                        if child != target_pos
                            && candidates.contains_position(child) == BitHit::Present
                        {
                            out.insert_position(child);
                        }
                    }
                });
            } else {
                for_each_position(candidates, |pos| {
                    let parent = tree.parent_of(pos);
                    if parent != pos && set.contains_position(parent) == BitHit::Present {
                        out.insert_position(pos);
                    }
                });
            }
        }
        (StepDirection::ToChild, ReachMode::Direct, Ans::Unconstrained | Ans::Pending) => {
            for_each_position(candidates, |pos| {
                if !tree.children_of(pos).is_empty() {
                    out.insert_position(pos);
                }
            });
        }
        (StepDirection::ToParent, ReachMode::Direct, Ans::Unconstrained | Ans::Pending) => {
            for_each_position(candidates, |pos| {
                let parent = tree.parent_of(pos);
                if parent != pos {
                    out.insert_position(pos);
                }
            });
        }
    }
    out
}

/// Evaluates a compiled lazy neighbor [`WitnessEdge`] into a filtered bitset without cloning inputs.
fn eval_lazy_edge<F>(
    program: &WitnessProgram,
    edge: WitnessEdge,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    use DomainMemoAnswer as Ans;
    let cand_reads_facts =
        program.syntax_only.get(edge.candidates.0).copied() == Some(SyntaxOnlyFlag::ReadsFacts);
    let target_syntax_only =
        program.syntax_only.get(edge.targets.0).copied() == Some(SyntaxOnlyFlag::SyntaxOnly);
    if cand_reads_facts && target_syntax_only {
        ensure_domain(program, edge.targets, file, eval);
        if let Some(Ans::Nodes { mask, .. }) = eval.domain_answers.get(edge.targets.0)
            && mask.has_any() == BitHit::Absent
        {
            return Ans::approx(WitnessBitMask::default());
        }
    }
    ensure_domain(program, edge.candidates, file, eval);
    let (cand_mask_empty, cand_prec) = match eval.domain_answers.get(edge.candidates.0) {
        Some(Ans::Nodes { mask, precision }) => (mask.has_any() == BitHit::Absent, *precision),
        Some(Ans::Unconstrained | Ans::Pending) | None => return Ans::Unconstrained,
    };
    if cand_mask_empty {
        return Ans::Nodes {
            mask: WitnessBitMask::default(),
            precision: cand_prec,
        };
    }
    if edge.reach == ReachMode::Direct
        && matches!(eval.domain_answers.get(edge.targets.0), Some(Ans::Pending))
        && is_pure_text_literals(program, edge.targets, Count::from(0_usize)) == Presence::Present
        && let Some(Ans::Nodes {
            mask: candidates, ..
        }) = eval.domain_answers.get(edge.candidates.0)
        && let Some(direct) =
            filter_direct_edge_text_literals(program, edge, candidates, cand_prec, file)
    {
        return direct;
    }
    ensure_domain(program, edge.targets, file, eval);
    let Some(Ans::Nodes {
        mask: candidates, ..
    }) = eval.domain_answers.get(edge.candidates.0)
    else {
        return Ans::Unconstrained;
    };
    let Some(targets) = eval.domain_answers.get(edge.targets.0) else {
        return Ans::Unconstrained;
    };
    let precision = match targets {
        Ans::Nodes {
            mask: target_mask,
            precision: target_prec,
        } => {
            if target_mask.has_any() == BitHit::Absent {
                return Ans::Nodes {
                    mask: WitnessBitMask::default(),
                    precision: cand_prec.combine(*target_prec),
                };
            }
            cand_prec.combine(*target_prec)
        }
        Ans::Unconstrained | Ans::Pending => DomainPrecision::Approximate,
    };
    let mask = filter_edge_candidates(file.tree(), edge, candidates, targets);
    Ans::Nodes { mask, precision }
}

/// Ensures [`ScreenDomain`] `id` is populated in `eval.domain_answers` without cloning the bitset.
fn ensure_domain<F>(program: &WitnessProgram, id: DomainId, file: &F, eval: &mut WitnessEvalState)
where
    F: ScreenFile,
{
    if id == DOMAIN_ANY || id == DOMAIN_EMPTY {
        return;
    }
    if let Some(cached) = eval.domain_answers.get(id.0)
        && !matches!(cached, DomainMemoAnswer::Pending)
    {
        return;
    }
    let result = if let Some(Some(edge)) = program.edges.get(id.0).copied() {
        eval_lazy_edge(program, edge, file, eval)
    } else if let Some(domain) = program.domains.get(id.0) {
        compute_domain(program, domain, file, eval)
    } else {
        DomainMemoAnswer::Unconstrained
    };
    if let Some(slot) = eval.domain_answers.get_mut(id.0) {
        *slot = result;
    }
}

/// Evaluates one [`ScreenDomain`] with per-file memoization, returning an owned copy for callers.
#[cfg(test)]
#[must_use = "Inspect the DomainMemoAnswer to check emptiness or extract certified nodes."]
pub(crate) fn eval_domain<F>(
    program: &WitnessProgram,
    id: DomainId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if id == DOMAIN_ANY {
        return DomainMemoAnswer::Unconstrained;
    }
    if id == DOMAIN_EMPTY {
        return DomainMemoAnswer::exact(WitnessBitMask::default());
    }
    ensure_domain(program, id, file, eval);
    match eval.domain_answers.get(id.0) {
        Some(cached) => cached.clone(),
        None => DomainMemoAnswer::Unconstrained,
    }
}

/// Evaluates `ScreenDomain::Parents` or `ScreenDomain::Children` without cloning the input bitset.
fn eval_neighbors<F>(
    program: &WitnessProgram,
    inner: DomainId,
    direction: StepDirection,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    ensure_domain(program, inner, file, eval);
    let Some(DomainMemoAnswer::Nodes { mask, precision }) = eval.domain_answers.get(inner.0) else {
        return DomainMemoAnswer::Unconstrained;
    };
    if mask.has_any() == BitHit::Absent {
        return DomainMemoAnswer::Nodes {
            mask: WitnessBitMask::default(),
            precision: *precision,
        };
    }
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    match direction {
        StepDirection::ToParent => for_each_position(mask, |pos| {
            let parent = tree.parent_of(pos);
            if parent != pos {
                out.insert_position(parent);
            }
        }),
        StepDirection::ToChild => for_each_position(mask, |pos| {
            for &child in tree.children_of(pos) {
                out.insert_position(child);
            }
        }),
    }
    DomainMemoAnswer::Nodes {
        mask: out,
        precision: *precision,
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

/// Filters `lhs_mask` directly against a `TextMatching` predicate without scanning the full file.
fn intersect_mask_text_matching<F>(
    program: &WitnessProgram,
    lhs_mask: &WitnessBitMask,
    lhs_precision: DomainPrecision,
    check: PatternCheck,
    file: &F,
    tag_cache: &mut TagSlotTable,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    }
    let PositionWords::Projected(words) = file.words() else {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    };
    let Some(pattern) = program.patterns.get(check.slot.0) else {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    };
    if matches!(pattern.outcome, CompiledOutcome::Refused) {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    }
    let matcher = CompiledWordMatcher {
        prepared: tag_cache.prepare(program.scope_tag, Count::from(check.slot.0)),
        polarity: check.polarity,
        pattern,
    };
    let mut last: Option<LastFilteredWord> = None;
    let mut mask = WitnessBitMask::default();
    let mut saw_unknown = Presence::Absent;
    for_each_position(lhs_mask, |pos| {
        if saw_unknown == Presence::Present {
            return;
        }
        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
        let Some(&word) = words.get(idx) else {
            return;
        };
        let hit = match last {
            Some(prev) if prev.word == word => prev.hit,
            Some(_) | None => {
                let computed = match_compiled_word_in_cache(matcher, word, file, tag_cache);
                last = Some(LastFilteredWord {
                    word,
                    hit: computed,
                });
                computed
            }
        };
        match hit {
            PatternMatch::Unknown => saw_unknown = Presence::Present,
            PatternMatch::Misses => {}
            PatternMatch::Matches => mask.insert_position(pos),
        }
    });
    if saw_unknown == Presence::Present {
        DomainMemoAnswer::approx(lhs_mask.clone())
    } else {
        DomainMemoAnswer::Nodes {
            mask,
            precision: lhs_precision,
        }
    }
}

/// Evaluates `ScreenDomain::TextMatching` over projected words under complete coverage.
fn eval_text_matching_domain<F>(
    program: &WitnessProgram,
    check: PatternCheck,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete {
        return DomainMemoAnswer::Unconstrained;
    }
    let PositionWords::Projected(words) = file.words() else {
        return DomainMemoAnswer::Unconstrained;
    };
    let Some(pattern) = program.patterns.get(check.slot.0) else {
        return DomainMemoAnswer::Unconstrained;
    };
    if matches!(pattern.outcome, CompiledOutcome::Refused) {
        return DomainMemoAnswer::Unconstrained;
    }
    let matcher = CompiledWordMatcher {
        prepared: eval
            .tag_cache
            .prepare(program.scope_tag, Count::from(check.slot.0)),
        polarity: check.polarity,
        pattern,
    };
    let zero_word = TextId::from(0_u32);
    let zero_match = match_compiled_word_in_cache(matcher, zero_word, file, &mut eval.tag_cache);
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
            let computed = match_compiled_word_in_cache(matcher, word, file, &mut eval.tag_cache);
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
                    mask.insert_position(Position::from(pos_u32));
                }
            }
        }
    }
    DomainMemoAnswer::exact(mask)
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

/// Inline capacity for stack-backed literal `TextId` sets before spilling to the heap.
const INLINE_LITERAL_IDS: usize = 16_usize;

/// Stack-first set of `TextId`s avoiding heap allocation for common literal text disjunctions.
struct LiteralIdSet {
    /// Stack storage for up to `INLINE_LITERAL_IDS` unique ids.
    inline: [TextId; INLINE_LITERAL_IDS],
    /// Number of valid entries in `inline`.
    len: Count,
    /// Overflow storage when a disjunction exceeds `INLINE_LITERAL_IDS` unique ids.
    overflow: Vec<TextId>,
}

impl LiteralIdSet {
    /// Creates an empty stack-backed `LiteralIdSet`.
    fn new() -> Self {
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
}

/// Collects every owner-interned `TextId` present in `file` for a pure `Text`/`Either` domain tree.
fn collect_pure_text_literal_ids<F>(
    program: &WitnessProgram,
    id: DomainId,
    file: &F,
    out: &mut LiteralIdSet,
) where
    F: ScreenFile,
{
    match program.domains.get(id.0) {
        Some(ScreenDomain::Text(spelling)) => {
            if let TextLookup::Found(word_id) = file.find(TextBytes::from(spelling.0.as_bytes())) {
                out.insert(word_id);
            }
        }
        Some(ScreenDomain::Either { left, right }) => {
            collect_pure_text_literal_ids(program, *left, file, out);
            collect_pure_text_literal_ids(program, *right, file, out);
        }
        _ => {}
    }
}

/// Filters `candidates` across a direct parent/child edge whose target is a pure `Text`/`Either`
/// literal tree without building `LiteralPosIndex`.
fn filter_direct_edge_text_literals<F>(
    program: &WitnessProgram,
    edge: WitnessEdge,
    candidates: &WitnessBitMask,
    cand_prec: DomainPrecision,
    file: &F,
) -> Option<DomainMemoAnswer>
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete {
        return None;
    }
    let PositionWords::Projected(words) = file.words() else {
        return None;
    };
    let mut targets = LiteralIdSet::new();
    collect_pure_text_literal_ids(program, edge.targets, file, &mut targets);
    if targets.is_empty() == Presence::Present {
        return Some(DomainMemoAnswer::Nodes {
            mask: WitnessBitMask::default(),
            precision: cand_prec,
        });
    }
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    match edge.direction {
        StepDirection::ToChild => {
            for_each_position(candidates, |pos| {
                if tree.children_of(pos).iter().copied().any(|child| {
                    let idx = usize::try_from(u32::from(child)).unwrap_or(usize::MAX);
                    words
                        .get(idx)
                        .is_some_and(|&word| targets.contains(word) == Presence::Present)
                }) {
                    out.insert_position(pos);
                }
            });
        }
        StepDirection::ToParent => {
            for_each_position(candidates, |pos| {
                let parent = tree.parent_of(pos);
                if parent != pos {
                    let idx = usize::try_from(u32::from(parent)).unwrap_or(usize::MAX);
                    if words
                        .get(idx)
                        .is_some_and(|&word| targets.contains(word) == Presence::Present)
                    {
                        out.insert_position(pos);
                    }
                }
            });
        }
    }
    Some(DomainMemoAnswer::Nodes {
        mask: out,
        precision: cand_prec,
    })
}

/// Filters `lhs_mask` directly against `ScreenDomain::NonEmptyText` without scanning the full file.
fn intersect_mask_non_empty_text<F>(
    lhs_mask: &WitnessBitMask,
    lhs_precision: DomainPrecision,
    file: &F,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete
        || core::str::from_utf8(<&[u8]>::from(file.source())).is_err()
    {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    }
    let PositionWords::Projected(words) = file.words() else {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    };
    let zero = TextId::from(0_u32);
    let empty_id = match file.find(TextBytes::from(EMPTY_BYTES)) {
        TextLookup::Found(found) => Some(found),
        TextLookup::Missing => None,
    };
    let mut mask = WitnessBitMask::default();
    for_each_position(lhs_mask, |pos| {
        let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
        if let Some(&word) = words.get(idx)
            && word != zero
            && Some(word) != empty_id
        {
            mask.insert_position(pos);
        }
    });
    DomainMemoAnswer::Nodes {
        mask,
        precision: lhs_precision,
    }
}

/// Evaluates `ScreenDomain::NonEmptyText` over projected words under complete UTF-8 coverage.
fn eval_non_empty_text_domain<F>(file: &F) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete
        || core::str::from_utf8(<&[u8]>::from(file.source())).is_err()
    {
        return DomainMemoAnswer::Unconstrained;
    }
    let PositionWords::Projected(words) = file.words() else {
        return DomainMemoAnswer::Unconstrained;
    };
    let zero = TextId::from(0_u32);
    let empty_id = match file.find(TextBytes::from(EMPTY_BYTES)) {
        TextLookup::Found(found) => Some(found),
        TextLookup::Missing => None,
    };
    let mut mask = WitnessBitMask::default();
    for (idx, &word) in words.iter().enumerate() {
        if word != zero
            && Some(word) != empty_id
            && let Ok(pos_u32) = u32::try_from(idx)
        {
            mask.insert_position(Position::from(pos_u32));
        }
    }
    DomainMemoAnswer::exact(mask)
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

/// Filters `lhs_mask` directly against a pure `Text`/`Either(Text, ...)` domain tree without
/// building `LiteralPosIndex`.
fn intersect_mask_text_literals<F>(
    program: &WitnessProgram,
    lhs_mask: &WitnessBitMask,
    lhs_precision: DomainPrecision,
    rhs: DomainId,
    file: &F,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    }
    if pure_text_has_empty_literal(program, rhs, Count::from(0_usize)) == Presence::Present
        && core::str::from_utf8(<&[u8]>::from(file.source())).is_err()
    {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    }
    let PositionWords::Projected(words) = file.words() else {
        return DomainMemoAnswer::approx(lhs_mask.clone());
    };
    let mut targets = LiteralIdSet::new();
    collect_pure_text_literal_ids(program, rhs, file, &mut targets);
    if targets.is_empty() == Presence::Present {
        return DomainMemoAnswer::Nodes {
            mask: WitnessBitMask::default(),
            precision: lhs_precision,
        };
    }
    let mut mask = WitnessBitMask::default();
    if let Some(single_id) = targets.single() {
        for_each_position(lhs_mask, |pos| {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if words.get(idx).copied() == Some(single_id) {
                mask.insert_position(pos);
            }
        });
    } else {
        for_each_position(lhs_mask, |pos| {
            let idx = usize::try_from(u32::from(pos)).unwrap_or(usize::MAX);
            if words
                .get(idx)
                .is_some_and(|&word| targets.contains(word) == Presence::Present)
            {
                mask.insert_position(pos);
            }
        });
    }
    DomainMemoAnswer::Nodes {
        mask,
        precision: lhs_precision,
    }
}

/// Evaluates `ScreenDomain::Both` preserving exactness metadata without cloning cached bitsets.
fn eval_both_domain<F>(
    program: &WitnessProgram,
    left: DomainId,
    right: DomainId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    use DomainMemoAnswer as Ans;
    let left_reads_facts =
        program.syntax_only.get(left.0).copied() == Some(SyntaxOnlyFlag::ReadsFacts);
    let right_syntax_only =
        program.syntax_only.get(right.0).copied() == Some(SyntaxOnlyFlag::SyntaxOnly);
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
    let (first, second) = if (left_reads_facts && right_syntax_only)
        || (right_syntax_only && left_is_text_scan && !right_is_text_scan)
    {
        (right, left)
    } else {
        (left, right)
    };
    ensure_domain(program, first, file, eval);
    if let Some(Ans::Nodes { mask, precision }) = eval.domain_answers.get(first.0) {
        if mask.has_any() == BitHit::Absent {
            return Ans::approx(WitnessBitMask::default());
        }
        if matches!(eval.domain_answers.get(second.0), Some(Ans::Pending)) {
            if let Some(ScreenDomain::TextMatching { pattern, polarity }) =
                program.domains.get(second.0)
            {
                return intersect_mask_text_matching(
                    program,
                    mask,
                    *precision,
                    PatternCheck {
                        slot: *pattern,
                        polarity: *polarity,
                    },
                    file,
                    &mut eval.tag_cache,
                );
            }
            if matches!(
                program.domains.get(second.0),
                Some(ScreenDomain::NonEmptyText)
            ) {
                return intersect_mask_non_empty_text(mask, *precision, file);
            }
            if is_pure_text_literals(program, second, Count::from(0_usize)) == Presence::Present {
                return intersect_mask_text_literals(program, mask, *precision, second, file);
            }
        }
    }
    ensure_domain(program, second, file, eval);
    match (
        eval.domain_answers.get(first.0),
        eval.domain_answers.get(second.0),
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
            mask: lm.intersect(rm),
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
    }
}

/// Evaluates `ScreenDomain::Either` preserving exactness metadata without cloning cached bitsets.
fn eval_either_domain<F>(
    program: &WitnessProgram,
    left: DomainId,
    right: DomainId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    use DomainMemoAnswer as Ans;
    ensure_domain(program, left, file, eval);
    ensure_domain(program, right, file, eval);
    match (
        eval.domain_answers.get(left.0),
        eval.domain_answers.get(right.0),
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
            mask: lm.unite(rm),
            precision: lp.combine(*rp),
        },
        (Some(Ans::Nodes { .. } | Ans::Unconstrained | Ans::Pending) | None, _) => {
            Ans::Unconstrained
        }
    }
}

/// Computes the uncached [`DomainMemoAnswer`] for `domain`.
fn compute_domain<F>(
    program: &WitnessProgram,
    domain: &ScreenDomain,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let tree = file.tree();
    match domain {
        ScreenDomain::Any => DomainMemoAnswer::Unconstrained,
        ScreenDomain::Empty => DomainMemoAnswer::exact(WitnessBitMask::default()),
        ScreenDomain::HasParent => {
            let elem_count = usize::from(tree.element_count());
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
                    if tree.parent_of(pos) != pos {
                        mask.insert_position(pos);
                    }
                }
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Kind(kind) => {
            if file.complete().kinds != ProjectionCoverage::Complete {
                return DomainMemoAnswer::Unconstrained;
            }
            let ids = tree.ids_of_kind(*kind);
            let mut mask = ids
                .last()
                .copied()
                .map_or_else(WitnessBitMask::default, WitnessBitMask::with_max_position);
            for &pos in ids {
                mask.insert_position(pos);
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Field(field) => {
            if file.complete().fields != ProjectionCoverage::Complete {
                return DomainMemoAnswer::Unconstrained;
            }
            let ids = tree.ids_of_field(*field);
            let mut mask = ids
                .last()
                .copied()
                .map_or_else(WitnessBitMask::default, WitnessBitMask::with_max_position);
            for &pos in ids {
                mask.insert_position(pos);
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Text(spelling) => {
            if file.complete().words != ProjectionCoverage::Complete {
                return DomainMemoAnswer::Unconstrained;
            }
            if spelling.0.is_empty() && core::str::from_utf8(<&[u8]>::from(file.source())).is_err()
            {
                return DomainMemoAnswer::Unconstrained;
            }
            match file.words() {
                PositionWords::NotProjected => DomainMemoAnswer::Unconstrained,
                PositionWords::Projected(words) => {
                    match file.find(TextBytes::from(spelling.0.as_bytes())) {
                        TextLookup::Found(word_id) => DomainMemoAnswer::exact(
                            eval.literal_positions.positions_of(word_id, words),
                        ),
                        TextLookup::Missing => DomainMemoAnswer::exact(WitnessBitMask::default()),
                    }
                }
            }
        }
        ScreenDomain::NonEmptyText => eval_non_empty_text_domain(file),
        ScreenDomain::TextMatching { pattern, polarity } => eval_text_matching_domain(
            program,
            PatternCheck {
                slot: *pattern,
                polarity: *polarity,
            },
            file,
            eval,
        ),
        ScreenDomain::Fact { .. }
        | ScreenDomain::FactMatching { .. }
        | ScreenDomain::FactScalar { .. } => eval_fact_domain(program, domain, file, eval),
        ScreenDomain::Both { left, right } => eval_both_domain(program, *left, *right, file, eval),
        ScreenDomain::Either { left, right } => {
            eval_either_domain(program, *left, *right, file, eval)
        }
        ScreenDomain::Parents(inner) => {
            eval_neighbors(program, *inner, StepDirection::ToParent, file, eval)
        }
        ScreenDomain::Children(inner) => {
            eval_neighbors(program, *inner, StepDirection::ToChild, file, eval)
        }
    }
}

/// Evaluates one [`ScreenNeed`] with per-file memoization and short-circuiting.
#[must_use = "Inspect NeedMemoAnswer to decide whether a witness root is proved empty."]
pub(crate) fn eval_need<F>(
    program: &WitnessProgram,
    id: NeedId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    if id == NEED_ANY {
        return NeedMemoAnswer::MayHold;
    }
    if id == NEED_EMPTY {
        return NeedMemoAnswer::Empty;
    }
    if let Some(&cached) = eval.need_answers.get(id.0)
        && cached != NeedMemoAnswer::Pending
    {
        return cached;
    }
    let Some(need) = program.needs.get(id.0) else {
        return NeedMemoAnswer::MayHold;
    };
    let answer = match need {
        ScreenNeed::Any | ScreenNeed::InvalidPattern(_) => NeedMemoAnswer::MayHold,
        ScreenNeed::Empty => NeedMemoAnswer::Empty,
        ScreenNeed::Some(domain) => {
            ensure_domain(program, *domain, file, eval);
            match eval.domain_answers.get(domain.0) {
                Some(DomainMemoAnswer::Nodes { mask, .. }) if mask.has_any() == BitHit::Absent => {
                    NeedMemoAnswer::Empty
                }
                Some(
                    DomainMemoAnswer::Nodes { .. }
                    | DomainMemoAnswer::Unconstrained
                    | DomainMemoAnswer::Pending,
                )
                | None => NeedMemoAnswer::MayHold,
            }
        }
        ScreenNeed::Both { left, right } => {
            if eval_need(program, *left, file, eval) == NeedMemoAnswer::Empty {
                NeedMemoAnswer::Empty
            } else {
                eval_need(program, *right, file, eval)
            }
        }
        ScreenNeed::Either { left, right } => {
            if eval_need(program, *left, file, eval) == NeedMemoAnswer::MayHold {
                NeedMemoAnswer::MayHold
            } else {
                eval_need(program, *right, file, eval)
            }
        }
        ScreenNeed::Terms { kind, terms } => {
            let (short, default_ans) = match kind {
                ConjunctionKind::All => (NeedMemoAnswer::Empty, NeedMemoAnswer::MayHold),
                ConjunctionKind::Any => (NeedMemoAnswer::MayHold, NeedMemoAnswer::Empty),
            };
            let mut result = default_ans;
            for &term in terms {
                if eval_need(program, term, file, eval) == short {
                    result = short;
                    break;
                }
            }
            result
        }
        ScreenNeed::PathMatches { pattern, polarity } => {
            let path: &str = file.path().into();
            match match_bytes_direct(
                program,
                *pattern,
                TextBytes::from(path.as_bytes()),
                *polarity,
            ) {
                PatternMatch::Matches | PatternMatch::Unknown => NeedMemoAnswer::MayHold,
                PatternMatch::Misses => NeedMemoAnswer::Empty,
            }
        }
        ScreenNeed::SyntaxMatches { pattern, polarity } => {
            eval_syntax_matches(program, *pattern, *polarity, file, eval)
        }
        ScreenNeed::RowExists(slot) => match probe_fact_exists(program, *slot, file, eval) {
            FactSlotStatus::Empty => NeedMemoAnswer::Empty,
            FactSlotStatus::Occupied | FactSlotStatus::Unknown | FactSlotStatus::Unread => {
                NeedMemoAnswer::MayHold
            }
        },
        ScreenNeed::FactColumnMatches {
            slot,
            column,
            pattern,
            polarity,
        } => eval_fact_column_need(program, *slot, *column, *pattern, *polarity, file, eval),
        ScreenNeed::FactColumnScalar { slot, column, test } => {
            eval_fact_column_scalar(program, *slot, *column, *test, file)
        }
    };
    if let Some(entry) = eval.need_answers.get_mut(id.0) {
        *entry = answer;
    }
    answer
}

/// Evaluates the compile-time syntax-only upper bound for `root_idx`.
///
/// Returning [`NeedMemoAnswer::Empty`] proves the full root is empty without probing any facts.
fn eval_root_syntax_bound<F>(
    program: &WitnessProgram,
    root_idx: RootIndex,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    let Some(&bound_need) = program.root_syntax_bounds.get(root_idx.0) else {
        return NeedMemoAnswer::MayHold;
    };
    if bound_need == NEED_ANY {
        return NeedMemoAnswer::MayHold;
    }
    eval_need(program, bound_need, file, eval)
}

/// Evaluates `root_idx` syntax-first: checks its syntax-only upper bound before probing facts.
fn eval_root_syntax_first<F>(
    program: &WitnessProgram,
    root_idx: RootIndex,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    if eval_root_syntax_bound(program, root_idx, file, eval) == NeedMemoAnswer::Empty {
        return NeedMemoAnswer::Empty;
    }
    let Some(&need_id) = program.roots.get(root_idx.0) else {
        return NeedMemoAnswer::MayHold;
    };
    eval_need(program, need_id, file, eval)
}

/// Outcome of evaluating a cut binding's crossing roots and origin domains.
struct CutBindingOutcome {
    /// Resulting checks verdict for the cut binding.
    verdict: Verdict,
    /// Number of non-empty crossing roots.
    alive_roots: Count,
}

/// Evaluates a cut binding's crossing roots and demanded origin domains.
fn evaluate_cut_binding<F>(
    screens: &Screens,
    binding: BindingNumber,
    plan: &BindingWitnessPlan,
    file: &F,
    scratch: &mut ScreenScratch,
) -> CutBindingOutcome
where
    F: ScreenFile,
{
    let program = &screens.program;
    let crossing_len = usize::from(plan.crossing_count);
    let mut absent_mask = vec![Presence::Present; crossing_len];
    let mut alive_roots = 0_usize;
    for (idx, &root_idx) in plan.roots.iter().enumerate() {
        if eval_root_syntax_first(program, root_idx, file, &mut scratch.eval)
            == NeedMemoAnswer::Empty
        {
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
        if file.projection_domain(binding, place) == DomainDemand::Needed
            && eval_root_syntax_first(program, domain_root.root, file, &mut scratch.eval)
                == NeedMemoAnswer::Empty
            && let Some(slot) = absent_mask.get_mut(usize::from(domain_root.input))
        {
            *slot = Presence::Absent;
        }
    }
    let any_absent = absent_mask.contains(&Presence::Absent);
    let all_absent =
        !absent_mask.is_empty() && absent_mask.iter().all(|&item| item == Presence::Absent);
    let verdict = if all_absent {
        let _old = scratch.absent.insert(binding, absent_mask);
        Verdict::DeferredEmpty
    } else if any_absent {
        let _old = scratch.absent.insert(binding, absent_mask);
        Verdict::Absent
    } else {
        Verdict::Run
    };
    CutBindingOutcome {
        verdict,
        alive_roots: Count::from(alive_roots),
    }
}

/// Reports whether `file` and `plan` meet the preconditions to attempt exact certification.
fn exact_preconditions_met<F>(plan: &BindingWitnessPlan, file: &F) -> Presence
where
    F: ScreenFile,
{
    let complete = file.complete();
    let tree = file.tree();
    let own_equals_whole = match usize::try_from(u32::from(tree.own_end())) {
        Ok(end) => end == usize::from(tree.element_count()),
        Err(_) => false,
    };
    if own_equals_whole
        && file.read_in_part().is_empty()
        && complete.words == ProjectionCoverage::Complete
        && complete.kinds == ProjectionCoverage::Complete
        && matches!(file.words(), PositionWords::Projected(_))
        && !plan.roots.is_empty()
    {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Certifies exact node sets for an uncut, whole binding when projections are complete.
fn certify_exact_nodes<F>(
    screens: &Screens,
    binding: BindingNumber,
    plan: &BindingWitnessPlan,
    file: &F,
    scratch: &mut ScreenScratch,
) -> Presence
where
    F: ScreenFile,
{
    let program = &screens.program;
    let prog_state = program;
    let mut masks = Vec::with_capacity(plan.roots.len());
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
        if eval_need(program, cert.guard, file, &mut scratch.eval) != NeedMemoAnswer::Empty {
            return Presence::Absent;
        }
        let all_facts_known = cert.facts.iter().all(|&slot| {
            prog_state
                .facts
                .get(slot.0)
                .is_some_and(|fact| !file.read_in_part().contains(&fact.relation))
                && probe_fact_exists(program, slot, file, &mut scratch.eval)
                    != FactSlotStatus::Unknown
        });
        if !all_facts_known {
            return Presence::Absent;
        }
        ensure_domain(program, cert.nodes, file, &mut scratch.eval);
        match scratch.eval.domain_answers.get(cert.nodes.0) {
            Some(DomainMemoAnswer::Nodes {
                mask,
                precision: DomainPrecision::Exact,
            }) => masks.push(mask.clone()),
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
    let _old = scratch.exact.insert(binding, masks);
    Presence::Present
}

/// Resets per-file witness evaluation scratch buffers ahead of a checks pass.
fn reset_checks_scratch(screens: &Screens, scratch: &mut ScreenScratch) {
    let prog_state = &screens.program;
    scratch.absent.clear();
    scratch.exact.clear();
    scratch.eval.reset_file(
        Count::from(prog_state.needs.len()),
        Count::from(prog_state.domains.len()),
        Count::from(prog_state.facts.len()),
    );
}

/// Outcome of pre-witness row-guard checks for a single binding.
enum GuardDecision {
    /// Binding already has a final verdict (`Skip`, `Run`, or uncut `DeferredEmpty`).
    Resolved(Verdict),
    /// Cut binding resolved to `DeferredEmpty` with `Count` absent crossings.
    DeferredEmptyCut(Count),
    /// Binding proceeds to witness evaluation.
    Evaluate,
}

/// Pre-fetched file guard snapshot hoisted once per checks pass.
struct GuardContext<'a> {
    /// Relations currently recorded as partial in this file.
    partials: &'a [ryo_relations::Relation],
    /// Parse recovery state of this file.
    parse: ParseRecovery,
}

/// Evaluates pre-witness row guards (deferred exclusion, recovered parse, partial reads, plan presence).
fn evaluate_binding_guard(
    screens: &Screens,
    binding: BindingNumber,
    verdict: Verdict,
    guard_ctx: &GuardContext<'_>,
    scratch: &ScreenScratch,
) -> GuardDecision {
    if verdict == Verdict::Skip {
        return GuardDecision::Resolved(Verdict::Skip);
    }
    let screen_state = screens;
    let prog_state = &screen_state.program;
    let partials = guard_ctx.partials;
    let recovered = guard_ctx.parse == ParseRecovery::Recovered;
    let clause_plan = screen_state.clauses.by_binding.get(&binding);
    let witness_plan = prog_state.by_binding.get(&binding);
    let reads_partial = witness_plan
        .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)))
        || clause_plan
            .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)));
    let has_late_reads = witness_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present)
        || clause_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present);

    if scratch.clauses.deferred_excluded.contains(&binding) {
        let is_cut = witness_plan.is_some_and(|plan| usize::from(plan.crossing_count) > 0_usize);
        let resolved =
            if reads_partial || (has_late_reads && !partials.is_empty()) || (is_cut && recovered) {
                Verdict::Run
            } else if has_late_reads {
                Verdict::DeferredEmpty
            } else if recovered {
                Verdict::Run
            } else {
                Verdict::DeferredEmpty
            };
        if resolved == Verdict::DeferredEmpty
            && let Some(plan) = witness_plan
            && usize::from(plan.crossing_count) > 0_usize
        {
            return GuardDecision::DeferredEmptyCut(plan.crossing_count);
        }
        return GuardDecision::Resolved(resolved);
    }
    if recovered || reads_partial {
        return GuardDecision::Resolved(Verdict::Run);
    }
    let Some(plan) = witness_plan else {
        return GuardDecision::Resolved(Verdict::Run);
    };
    if plan.roots.is_empty() {
        return GuardDecision::Resolved(Verdict::Run);
    }
    GuardDecision::Evaluate
}

/// Summary of evaluating all witness roots for one uncut binding.
struct UncutRootOutcome {
    /// `Presence::Present` when every root evaluated empty.
    all_empty: Presence,
    /// Number of non-empty roots.
    alive_roots: Count,
}

/// Evaluates witness roots for one uncut binding.
fn evaluate_uncut_roots<F>(
    screens: &Screens,
    plan: &BindingWitnessPlan,
    file: &F,
    scratch: &mut ScreenScratch,
) -> UncutRootOutcome
where
    F: ScreenFile,
{
    let program = &screens.program;
    let mut alive_roots = 0_usize;
    for &root_idx in &plan.roots {
        let is_empty = eval_root_syntax_first(program, root_idx, file, &mut scratch.eval)
            == NeedMemoAnswer::Empty;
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

/// Phase 1 of checks: evaluates compile-time syntax-only upper bounds across all active
/// bindings before any fact witness is probed, resolving syntax-provably-empty bindings in place.
fn run_syntax_phase<F>(
    screens: &Screens,
    bindings: &[BindingNumber],
    file: &F,
    scratch: &mut ScreenScratch,
    verdicts: &mut [Verdict],
) where
    F: ScreenFile,
{
    let program = &screens.program;
    let active_len = scratch.eval.active_bindings.len();
    let mut write_idx = 0_usize;
    for pos in 0_usize..active_len {
        let Some(&idx_count) = scratch.eval.active_bindings.get(pos) else {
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
                    eval_root_syntax_bound(program, root_idx, file, &mut scratch.eval)
                        == NeedMemoAnswer::Empty
                })
        } else {
            plan.roots.iter().all(|&root_idx| {
                eval_root_syntax_bound(program, root_idx, file, &mut scratch.eval)
                    == NeedMemoAnswer::Empty
            })
        };
        if all_syntax_empty {
            let prev_pairs = usize::from(scratch.eval.distinct_pairs);
            scratch.eval.distinct_pairs = Count::from(prev_pairs.saturating_add(1_usize));
            if let Some(verdict) = verdicts.get_mut(idx) {
                if crossing_len > 0_usize {
                    let _old = scratch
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
        if let Some(slot) = scratch.eval.active_bindings.get_mut(write_idx) {
            *slot = idx_count;
        }
        write_idx = write_idx.saturating_add(1_usize);
    }
    scratch.eval.active_bindings.truncate(write_idx);
}

/// Executes the pure unmeasured post-fill checks pass for direct `Screens::checks` delegation.
pub(crate) fn run_checks_pass_unmeasured<F>(
    screens: &Screens,
    bindings: &[BindingNumber],
    file: &F,
    scratch: &mut ScreenScratch,
    verdicts: &mut [Verdict],
) where
    F: ScreenFile,
{
    reset_checks_scratch(screens, scratch);
    let partials_cow = file.read_in_part();
    let guard_ctx = GuardContext {
        partials: partials_cow.as_ref(),
        parse: file.parse(),
    };
    for (idx, (&binding, verdict)) in bindings.iter().zip(verdicts.iter_mut()).enumerate() {
        match evaluate_binding_guard(screens, binding, *verdict, &guard_ctx, scratch) {
            GuardDecision::Resolved(resolved) => *verdict = resolved,
            GuardDecision::DeferredEmptyCut(crossing_count) => {
                let _old = scratch
                    .absent
                    .insert(binding, vec![Presence::Absent; usize::from(crossing_count)]);
                *verdict = Verdict::DeferredEmpty;
            }
            GuardDecision::Evaluate => scratch.eval.active_bindings.push(Count::from(idx)),
        }
    }

    run_syntax_phase(screens, bindings, file, scratch, verdicts);

    let prog_state = &screens.program;
    let active_len = scratch.eval.active_bindings.len();
    for pos in 0_usize..active_len {
        let Some(&idx_count) = scratch.eval.active_bindings.get(pos) else {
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
        let prev_pairs = usize::from(scratch.eval.distinct_pairs);
        scratch.eval.distinct_pairs = Count::from(prev_pairs.saturating_add(1_usize));

        if usize::from(plan.crossing_count) > 0_usize {
            let outcome = evaluate_cut_binding(screens, binding, plan, file, scratch);
            *verdict = outcome.verdict;
            continue;
        }
        let outcome = evaluate_uncut_roots(screens, plan, file, scratch);
        if outcome.all_empty == Presence::Present {
            *verdict = if plan.has_late_reads == Presence::Present {
                Verdict::DeferredEmpty
            } else {
                Verdict::Skip
            };
            continue;
        }
        if exact_preconditions_met(plan, file) == Presence::Present
            && certify_exact_nodes(screens, binding, plan, file, scratch) == Presence::Present
        {
            *verdict = Verdict::ExactCandidate;
        } else {
            *verdict = Verdict::Run;
        }
    }
}

/// Default [`WitnessRun`] service executing the post-fill checks pass.
#[derive(Clone, Debug)]
pub struct WitnessRunService<I> {
    /// Measuring adapter injected at composition time.
    instruments: I,
}

impl<I> WitnessRunService<I>
where
    I: Instruments,
{
    /// Builds the checks-pass service with its measuring kit.
    #[must_use = "Constructing WitnessRunService has no effect unless handed to ScreenService or WitnessRun::checks is called."]
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Attempts exact certification under `screen.checks.exact`, returning whether certification succeeded.
    fn try_certify_exact<F>(
        &self,
        screens: &Screens,
        binding: BindingNumber,
        plan: &BindingWitnessPlan,
        file: &F,
        scratch: &mut ScreenScratch,
    ) -> Presence
    where
        F: ScreenFile,
    {
        if exact_preconditions_met(plan, file) == Presence::Absent {
            return Presence::Absent;
        }
        let exact_start = self.instruments.enter(ScreenPoint::ChecksExact.into());
        let certified = certify_exact_nodes(screens, binding, plan, file, scratch);
        let certified_count = u64::from(certified == Presence::Present);
        self.instruments.leave(
            exact_start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(certified_count),
            }],
        );
        certified
    }

    /// Executes the instrumented checks pass over `bindings`, returning the count left `Run`.
    fn run_checks_pass<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) -> Count
    where
        F: ScreenFile,
    {
        reset_checks_scratch(screens, scratch);
        let prog_state = &screens.program;
        let mut survivors = 0_usize;
        let mut alive_roots = 0_usize;
        let mut guards_tried = 0_usize;

        let guard_start = self.instruments.enter(ScreenPoint::ChecksRowGuards.into());
        let partials_cow = file.read_in_part();
        let guard_ctx = GuardContext {
            partials: partials_cow.as_ref(),
            parse: file.parse(),
        };
        for (idx, (&binding, verdict)) in bindings.iter().zip(verdicts.iter_mut()).enumerate() {
            if *verdict != Verdict::Skip {
                guards_tried = guards_tried.saturating_add(1_usize);
            }
            match evaluate_binding_guard(screens, binding, *verdict, &guard_ctx, scratch) {
                GuardDecision::Resolved(resolved) => {
                    *verdict = resolved;
                    if resolved == Verdict::Run {
                        survivors = survivors.saturating_add(1_usize);
                    }
                }
                GuardDecision::DeferredEmptyCut(crossing_count) => {
                    let _old = scratch
                        .absent
                        .insert(binding, vec![Presence::Absent; usize::from(crossing_count)]);
                    *verdict = Verdict::DeferredEmpty;
                }
                GuardDecision::Evaluate => scratch.eval.active_bindings.push(Count::from(idx)),
            }
        }
        self.instruments.leave(
            guard_start,
            &[MeasurementCount {
                name: ScreenCount::RowsIn.into(),
                value: CountAmount::from(u64::try_from(guards_tried).unwrap_or(u64::MAX)),
            }],
        );

        let witness_start = self.instruments.enter(ScreenPoint::ChecksWitness.into());
        run_syntax_phase(screens, bindings, file, scratch, verdicts);
        let active_len = scratch.eval.active_bindings.len();
        for pos in 0_usize..active_len {
            let Some(&idx_count) = scratch.eval.active_bindings.get(pos) else {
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
            let prev_pairs = usize::from(scratch.eval.distinct_pairs);
            scratch.eval.distinct_pairs = Count::from(prev_pairs.saturating_add(1_usize));

            if usize::from(plan.crossing_count) > 0_usize {
                let outcome = evaluate_cut_binding(screens, binding, plan, file, scratch);
                alive_roots = alive_roots.saturating_add(usize::from(outcome.alive_roots));
                *verdict = outcome.verdict;
                if outcome.verdict == Verdict::Run {
                    survivors = survivors.saturating_add(1_usize);
                }
                continue;
            }

            let outcome = evaluate_uncut_roots(screens, plan, file, scratch);
            alive_roots = alive_roots.saturating_add(usize::from(outcome.alive_roots));
            if outcome.all_empty == Presence::Present {
                *verdict = if plan.has_late_reads == Presence::Present {
                    Verdict::DeferredEmpty
                } else {
                    Verdict::Skip
                };
                continue;
            }

            if self.try_certify_exact(screens, binding, plan, file, scratch) == Presence::Present {
                *verdict = Verdict::ExactCandidate;
            } else {
                *verdict = Verdict::Run;
                survivors = survivors.saturating_add(1_usize);
            }
        }
        self.instruments.leave(
            witness_start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(alive_roots).unwrap_or(u64::MAX)),
            }],
        );
        Count::from(survivors)
    }
}

impl<I> WitnessRun for WitnessRunService<I>
where
    I: Instruments,
{
    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        let start = self.instruments.enter(ScreenPoint::ScreenChecks.into());
        let not_skipped_before = verdicts
            .iter()
            .take(bindings.len())
            .filter(|&&verdict| verdict != Verdict::Skip)
            .count();
        let survivors = self.run_checks_pass(screens, bindings, file, scratch, verdicts);
        for verdict in verdicts.iter().take(bindings.len()) {
            let outcome = match verdict {
                Verdict::Run => ScreenOutcome::Run,
                Verdict::Absent => ScreenOutcome::Absent,
                Verdict::Skip => ScreenOutcome::Skip,
                Verdict::ExactCandidate => ScreenOutcome::ExactCandidate,
                Verdict::DeferredEmpty => ScreenOutcome::DeferredEmpty,
            };
            self.instruments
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
        self.instruments.leave(start, &counts);
    }
}
