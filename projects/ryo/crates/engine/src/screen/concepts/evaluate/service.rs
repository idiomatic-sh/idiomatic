// ignore: idiomatic.arch/file-length - Cohesive per-file witness evaluator combining domain/need evaluation, bitset/cache primitives, and WitnessRunService after schema-shape and types-shape consolidation.
//! Per-file witness evaluator, bitset/cache primitives, and `WitnessRunService`.

use super::constants::{
    BITS_PER_WORD, LITERAL_LIST_END, PREDICATE_HASH_MUL, SCOPE_HASH_MUL, TAG_CACHE_MASK,
    TAG_CACHE_SLOTS, UNSUPPORTED_SCOPE,
};
use super::interface::WitnessRun;
use super::types::{
    BitHit, BitWord, DistinctWordScan, DomainMemoAnswer, DomainPrecision, FactSlotStatus,
    LazyFactIndex, LiteralPosIndex, NeedMemoAnswer, PosLink, PredicateTag, SlotVerdict,
    TagSlotTable, TaggedSlot, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::compile::types::{
    BindingWitnessPlan, ConjunctionKind, DOMAIN_ANY, DOMAIN_EMPTY, DomainId, NEED_ANY, NEED_EMPTY,
    NeedId, ReachMode, ScopeTag, ScreenDomain, ScreenNeed, StepDirection, WitnessEdge,
    WitnessProgram,
};
use crate::screen::concepts::patterns::service::match_bytes_direct;
use crate::screen::concepts::patterns::types::PatternMatch;
use crate::screen::concepts::probe::service::{
    eval_fact_column_need, eval_fact_column_scalar, eval_fact_domain, eval_syntax_matches,
    eval_text_matching_domain, for_each_position, probe_fact_exists,
};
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
}

impl LiteralPosIndex {
    /// Clears the inverted index and resets the last-file delta at a file boundary.
    pub(crate) fn clear(&mut self) {
        self.heads.clear();
        self.previous.clear();
        self.scanned_delta = Count::from(0_usize);
    }

    /// Indexes any unindexed tail of `words` and returns all tree positions holding `target`.
    #[must_use = "Use the returned WitnessBitMask as the positions matching this literal."]
    pub(crate) fn positions_of(&mut self, target: TextId, words: &[TextId]) -> WitnessBitMask {
        let end = PosLink(LITERAL_LIST_END);
        let already = self.previous.len();
        if let Some(tail) = words.get(already..) {
            for &word in tail {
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
        self.literal_positions.clear();
        self.distinct_words.clear();
        self.need_answers.clear();
        self.need_answers
            .resize(usize::from(need_count), NeedMemoAnswer::Pending);
        self.domain_answers.clear();
        self.domain_answers
            .resize(usize::from(domain_count), DomainMemoAnswer::Pending);
        self.fact_status.clear();
        self.fact_status
            .resize(usize::from(fact_count), FactSlotStatus::Unread);
        self.active_bindings.clear();
        self.distinct_pairs = Count::from(0_usize);
    }
}

impl TagSlotTable {
    /// Looks up or computes the pattern verdict for `(scope, predicate, subject)`, never caching
    /// `None` (`Unknown`) outcomes.
    #[must_use = "Inspect the SlotVerdict to decide whether the word matched."]
    pub(crate) fn probe(
        &mut self,
        scope: ScopeTag,
        predicate: Count,
        subject: TextId,
        compute: impl FnOnce() -> Option<SlotVerdict>,
    ) -> Option<SlotVerdict> {
        let Ok(pred_u32) = u32::try_from(usize::from(predicate)) else {
            return compute();
        };
        if scope.0 == UNSUPPORTED_SCOPE {
            return compute();
        }
        if self.slots.is_empty() {
            self.slots.resize(TAG_CACHE_SLOTS, TaggedSlot::default());
        }
        let scope_mix = usize::try_from(scope.0 ^ (scope.0 >> 32_u32)).unwrap_or(usize::MAX);
        let subject_usize = usize::try_from(u32::from(subject)).unwrap_or(0_usize);
        let slot_idx = (usize::from(predicate).wrapping_mul(PREDICATE_HASH_MUL)
            ^ scope_mix.wrapping_mul(SCOPE_HASH_MUL)
            ^ subject_usize)
            & TAG_CACHE_MASK;
        let Some(entry) = self.slots.get_mut(slot_idx) else {
            return compute();
        };
        let pred_tag = PredicateTag(pred_u32);
        if entry.scope == scope && entry.predicate == pred_tag && entry.subject == subject {
            return Some(entry.outcome);
        }
        let computed = compute()?;
        *entry = TaggedSlot {
            scope,
            predicate: pred_tag,
            subject,
            outcome: computed,
        };
        Some(computed)
    }
}

/// Evaluates a compiled lazy neighbor [`WitnessEdge`] into a filtered bitset.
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
    let Ans::Nodes {
        mask: candidates,
        precision: cand_prec,
    } = eval_domain(program, edge.candidates, file, eval)
    else {
        return Ans::Unconstrained;
    };
    if candidates.has_any() == BitHit::Absent {
        return Ans::Nodes {
            mask: WitnessBitMask::default(),
            precision: cand_prec,
        };
    }
    let targets = eval_domain(program, edge.targets, file, eval);
    let precision = match &targets {
        Ans::Nodes { precision, .. } => cand_prec.combine(*precision),
        Ans::Unconstrained | Ans::Pending => DomainPrecision::Approximate,
    };
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    let target_hit = |pos: Position| match &targets {
        Ans::Unconstrained | Ans::Pending => true,
        Ans::Nodes { mask: set, .. } => set.contains_position(pos) == BitHit::Present,
    };
    for_each_position(&candidates, |pos| {
        let matched = match (edge.direction, edge.reach) {
            (StepDirection::ToChild, ReachMode::Direct) => {
                tree.children_of(pos).iter().copied().any(target_hit)
            }
            (StepDirection::ToParent, ReachMode::Direct) => {
                let parent = tree.parent_of(pos);
                parent != pos && target_hit(parent)
            }
        };
        if matched {
            out.insert_position(pos);
        }
    });
    Ans::Nodes {
        mask: out,
        precision,
    }
}

/// Evaluates one [`ScreenDomain`] with per-file memoization.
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
    if let Some(cached) = eval.domain_answers.get(id.0)
        && !matches!(cached, DomainMemoAnswer::Pending)
    {
        return cached.clone();
    }
    let result = if let Some(Some(edge)) = program.edges.get(id.0).copied() {
        eval_lazy_edge(program, edge, file, eval)
    } else if let Some(domain) = program.domains.get(id.0) {
        compute_domain(program, domain, file, eval)
    } else {
        DomainMemoAnswer::Unconstrained
    };
    if let Some(slot) = eval.domain_answers.get_mut(id.0) {
        *slot = result.clone();
    }
    result
}

/// Evaluates `ScreenDomain::Parents` or `ScreenDomain::Children`.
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
    let DomainMemoAnswer::Nodes { mask, precision } = eval_domain(program, inner, file, eval)
    else {
        return DomainMemoAnswer::Unconstrained;
    };
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    match direction {
        StepDirection::ToParent => for_each_position(&mask, |pos| {
            let parent = tree.parent_of(pos);
            if parent != pos {
                out.insert_position(parent);
            }
        }),
        StepDirection::ToChild => for_each_position(&mask, |pos| {
            for &child in tree.children_of(pos) {
                out.insert_position(child);
            }
        }),
    }
    DomainMemoAnswer::Nodes {
        mask: out,
        precision,
    }
}

/// Evaluates `ScreenDomain::Both` preserving exactness metadata.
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
    let lhs = eval_domain(program, left, file, eval);
    if let Ans::Nodes { mask, .. } = &lhs
        && mask.has_any() == BitHit::Absent
    {
        return Ans::approx(WitnessBitMask::default());
    }
    match (lhs, eval_domain(program, right, file, eval)) {
        (
            Ans::Nodes {
                mask: lm,
                precision: lp,
            },
            Ans::Nodes {
                mask: rm,
                precision: rp,
            },
        ) => Ans::Nodes {
            mask: lm.intersect(&rm),
            precision: lp.combine(rp),
        },
        (Ans::Nodes { mask, .. }, Ans::Unconstrained | Ans::Pending)
        | (Ans::Unconstrained | Ans::Pending, Ans::Nodes { mask, .. }) => Ans::approx(mask),
        (Ans::Unconstrained | Ans::Pending, Ans::Unconstrained | Ans::Pending) => {
            Ans::Unconstrained
        }
    }
}

/// Evaluates `ScreenDomain::Either` preserving exactness metadata.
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
    match (
        eval_domain(program, left, file, eval),
        eval_domain(program, right, file, eval),
    ) {
        (
            Ans::Nodes {
                mask: lm,
                precision: lp,
            },
            Ans::Nodes {
                mask: rm,
                precision: rp,
            },
        ) => Ans::Nodes {
            mask: lm.unite(&rm),
            precision: lp.combine(rp),
        },
        (Ans::Nodes { .. } | Ans::Unconstrained | Ans::Pending, _) => Ans::Unconstrained,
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
            let mut mask = WitnessBitMask::default();
            for raw in 0_usize..usize::from(tree.element_count()) {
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
            let mut mask = WitnessBitMask::default();
            for &pos in tree.ids_of_kind(*kind) {
                mask.insert_position(pos);
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Field(field) => {
            if file.complete().fields != ProjectionCoverage::Complete {
                return DomainMemoAnswer::Unconstrained;
            }
            let mut mask = WitnessBitMask::default();
            for &pos in tree.ids_of_field(*field) {
                mask.insert_position(pos);
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Text(spelling) => {
            if file.complete().words != ProjectionCoverage::Complete {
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
        ScreenDomain::TextMatching { pattern, polarity } => {
            eval_text_matching_domain(program, *pattern, *polarity, file, eval)
        }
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
        ScreenNeed::Some(domain) => match eval_domain(program, *domain, file, eval) {
            DomainMemoAnswer::Nodes { mask, .. } if mask.has_any() == BitHit::Absent => {
                NeedMemoAnswer::Empty
            }
            DomainMemoAnswer::Nodes { .. }
            | DomainMemoAnswer::Unconstrained
            | DomainMemoAnswer::Pending => NeedMemoAnswer::MayHold,
        },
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
    let prog_state = program;
    let crossing_len = usize::from(plan.crossing_count);
    let mut absent_mask = vec![Presence::Present; crossing_len];
    let mut alive_roots = 0_usize;
    for (idx, &root_idx) in plan.roots.iter().enumerate() {
        if let Some(&need_id) = prog_state.roots.get(root_idx.0) {
            if eval_need(program, need_id, file, &mut scratch.eval) == NeedMemoAnswer::Empty {
                if let Some(slot) = absent_mask.get_mut(idx) {
                    *slot = Presence::Absent;
                }
            } else {
                alive_roots = alive_roots.saturating_add(1_usize);
            }
        }
    }
    for domain_root in &plan.domain_roots {
        let place = FrontierPlace {
            rule: plan.rule,
            input: domain_root.input,
        };
        if file.projection_domain(binding, place) == DomainDemand::Needed
            && let Some(&need_id) = prog_state.roots.get(domain_root.root.0)
            && eval_need(program, need_id, file, &mut scratch.eval) == NeedMemoAnswer::Empty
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
    if file.read_in_part().is_empty()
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
        match eval_domain(program, cert.nodes, file, &mut scratch.eval) {
            DomainMemoAnswer::Nodes {
                mask,
                precision: DomainPrecision::Exact,
            } => masks.push(mask),
            DomainMemoAnswer::Nodes {
                precision: DomainPrecision::Approximate,
                ..
            }
            | DomainMemoAnswer::Unconstrained
            | DomainMemoAnswer::Pending => {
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
enum GuardDecision<'a> {
    /// Binding already has a final verdict (`Skip`, `Run`, or `DeferredEmpty`).
    Resolved(Verdict),
    /// Binding proceeds to witness evaluation against `plan`.
    Evaluate(&'a BindingWitnessPlan),
}

/// Evaluates pre-witness row guards (deferred exclusion, recovered parse, partial reads, plan presence).
fn evaluate_binding_guard<'a, F>(
    screens: &'a Screens,
    binding: BindingNumber,
    verdict: Verdict,
    file: &F,
    scratch: &ScreenScratch,
) -> GuardDecision<'a>
where
    F: ScreenFile,
{
    if verdict == Verdict::Skip {
        return GuardDecision::Resolved(Verdict::Skip);
    }
    let screen_state = screens;
    let prog_state = &screen_state.program;
    let partials = file.read_in_part();
    let recovered = file.parse() == ParseRecovery::Recovered;
    let clause_plan = screen_state.clauses.by_binding.get(&binding);
    let witness_plan = prog_state.by_binding.get(&binding);
    let reads_partial = witness_plan
        .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)))
        || clause_plan
            .is_some_and(|plan| plan.filled_reads.iter().any(|rel| partials.contains(rel)));
    let has_late_reads = witness_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present)
        || clause_plan.is_some_and(|plan| plan.has_late_reads == Presence::Present);

    if scratch.clauses.deferred_excluded.contains(&binding) {
        let resolved = if reads_partial || (has_late_reads && !partials.is_empty()) {
            Verdict::Run
        } else if has_late_reads {
            Verdict::DeferredEmpty
        } else if recovered {
            Verdict::Run
        } else {
            Verdict::DeferredEmpty
        };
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
    GuardDecision::Evaluate(plan)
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
    let prog_state = program;
    let mut alive_roots = 0_usize;
    for root_idx in &plan.roots {
        let is_empty = prog_state.roots.get(root_idx.0).is_some_and(|&need_id| {
            eval_need(program, need_id, file, &mut scratch.eval) == NeedMemoAnswer::Empty
        });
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

    for (&binding, verdict) in bindings.iter().zip(verdicts.iter_mut()) {
        let plan = match evaluate_binding_guard(screens, binding, *verdict, file, scratch) {
            GuardDecision::Resolved(resolved) => {
                *verdict = resolved;
                continue;
            }
            GuardDecision::Evaluate(plan) => plan,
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
        for (idx, (&binding, verdict)) in bindings.iter().zip(verdicts.iter_mut()).enumerate() {
            if *verdict != Verdict::Skip {
                guards_tried = guards_tried.saturating_add(1_usize);
            }
            match evaluate_binding_guard(screens, binding, *verdict, file, scratch) {
                GuardDecision::Resolved(resolved) => {
                    *verdict = resolved;
                    if resolved == Verdict::Run {
                        survivors = survivors.saturating_add(1_usize);
                    }
                }
                GuardDecision::Evaluate(_) => scratch.eval.active_bindings.push(Count::from(idx)),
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
