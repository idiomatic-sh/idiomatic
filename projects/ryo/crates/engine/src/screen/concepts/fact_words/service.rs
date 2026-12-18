//! Fact-backed predicates and text evaluation using the caller-selected comparator.
use super::types::{
    CachedFactReader, FactWordTarget, NodeDomainPredicate, ProjectedFactKey, ScanPolicy, SeenMark,
};
use crate::screen::concepts::compile::types::{
    FactColumnFilter, FactScalarTest, FactSlot, FlagTarget, PatternSlot, Polarity, ScreenDomain,
    WitnessProgram,
};
use crate::screen::concepts::fact_words::interface::{
    FactWordsServicePort, FactWordsSessionServicePort,
};
use crate::screen::concepts::probe::types::{CompiledWordMatcher, LastWordHit, PatternCheck};
use crate::screen::concepts::witness_run::constants::{
    BITS_PER_WORD, LITERAL_LIST_END, MAX_FACT_BITMASK_KEY, MAX_FACT_WORD_BITSET_ID, TAG_CACHE_MASK,
};
use crate::screen::concepts::witness_run::types::RemainingWords;
use crate::screen::concepts::witness_run::types::{
    BitWord, DomainMemoAnswer, FactColumnIndex, FactColumnKey, FactColumnWords, FactSlotStatus,
    IndexedWord, NeedMemoAnswer, PosLink, PreparedTagProbe, SlotVerdict, TagSlotTable, TaggedSlot,
    WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::word_patterns::interface::WordPatternsServicePort;
use crate::screen::concepts::word_patterns::types::{CompiledOutcome, PatternMatch};
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::types::{
    Facts, PositionWords, ProjectionCoverage, RowsKnown, ScreenCount, ScreenPoint, ScreenWord,
};

use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_operators::compare::types::Comparator;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, Position, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_tree::tree_read::types::Presence;
use std::collections::hash_map::Entry;
/// Convert an offset to a representable table row.
fn row_number(idx: Count) -> Option<RowNumber> {
    let Ok(val) = u32::try_from(usize::from(idx)) else {
        return None;
    };
    Some(RowNumber::from(val))
}

/// Compare a decoded scalar.
fn fact_scalar_holds(cell: CellWord, test: FactScalarTest) -> Presence {
    let raw = u64::from(cell);
    if raw == u64::MAX {
        return Presence::Absent;
    }
    let matched = match test {
        FactScalarTest::Number { comparator, value } => {
            let lhs = raw.cast_signed();
            let rhs = i64::from(value);
            match comparator {
                Comparator::Equal => lhs == rhs,
                Comparator::NotEqual => lhs != rhs,
                Comparator::Less => lhs < rhs,
                Comparator::LessOrEqual => lhs <= rhs,
                Comparator::Greater => lhs > rhs,
                Comparator::GreaterOrEqual => lhs >= rhs,
            }
        }
        FactScalarTest::Flag(FlagTarget::True) => raw == 1_u64,
        FactScalarTest::Flag(FlagTarget::False) => raw == 0_u64,
    };
    if matched {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Check that the column supports this predicate.
const fn scalar_kind_matches(kind: CellKind, test: FactScalarTest) -> Presence {
    let matched = match test {
        FactScalarTest::Number { .. } => matches!(kind, CellKind::Number),
        FactScalarTest::Flag(_) => matches!(kind, CellKind::Flag),
    };
    if matched {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Record a fresh word for the current column.
fn mark_seen_word(seen: &mut Vec<BitWord>, unique: &mut Vec<TextId>, word: TextId) -> SeenMark {
    let raw_u32 = u32::from(word);
    if raw_u32 >= MAX_FACT_WORD_BITSET_ID {
        return SeenMark::OutOfRange;
    }
    let Ok(raw) = usize::try_from(raw_u32) else {
        return SeenMark::OutOfRange;
    };
    let block = raw / BITS_PER_WORD;
    if seen.len() <= block {
        seen.resize(block + 1_usize, BitWord(0_u64));
    }
    let bit = 1_u64 << (raw % BITS_PER_WORD);
    if let Some(entry) = seen.get_mut(block) {
        if (entry.0 & bit) != 0_u64 {
            return SeenMark::Duplicate;
        }
        entry.0 |= bit;
        unique.push(word);
        return SeenMark::Fresh;
    }
    SeenMark::OutOfRange
}

/// Release touched bits.
fn clear_seen_words(seen: &mut [BitWord], unique: &[TextId]) {
    for &word in unique {
        let Ok(raw) = usize::try_from(u32::from(word)) else {
            continue;
        };
        if let Some(slot) = seen.get_mut(raw / BITS_PER_WORD) {
            slot.0 = 0_u64;
        }
    }
}

/// Compiled pattern policy and recorder for fact-backed witness evaluation.
pub(super) struct FactWordsService<P, I> {
    /// Selected comparison policy.
    patterns: P,
    /// File scan instrumentation.
    instruments: I,
}

/// Borrowed fact-word evaluation reader pairing a [`FactWordsService`] owner and one open file.
pub(super) struct FactWordsReader<'a, P, F> {
    /// Owning comparator and instrumentation policy.
    owner: &'a P,
    /// Bound file projection.
    file: &'a F,
}

impl<P: WordPatternsServicePort, I: Instruments> FactWordsService<P, I> {
    /// Bind the pattern policy and recorder.
    pub(super) fn new(patterns: P, instruments: I) -> Self {
        Self {
            patterns,
            instruments,
        }
    }
}
impl<P: WordPatternsServicePort, I: Instruments> FactWordsServicePort for FactWordsService<P, I> {
    type Recorder = I;
    type Patterns = P;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn patterns(&self) -> &P {
        &self.patterns
    }
    type Session<'a, F>
        = FactWordsReader<'a, Self, F>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}
impl<'a, W, F> From<(&'a W, &'a F)> for FactWordsReader<'a, W, F> {
    fn from((owner, file): (&'a W, &'a F)) -> Self {
        Self { owner, file }
    }
}
impl<P: WordPatternsServicePort, I: Instruments, F: ScreenFileServicePort>
    FactWordsReader<'_, FactWordsService<P, I>, F>
{
    /// Resolve known emptiness before requesting a reader.
    fn fact_reader(&self, relation: Relation) -> CachedFactReader<F::Reader<'_>> {
        match self.file.rows_known(relation) {
            RowsKnown::NoRows => CachedFactReader::Empty,
            RowsKnown::Rows | RowsKnown::Unknown => match self.file.facts(relation) {
                Facts::Rows(reader) if usize::from(reader.rows()) == 0_usize => {
                    CachedFactReader::Empty
                }
                Facts::Rows(reader) => CachedFactReader::Rows(reader),
                Facts::Unknown => CachedFactReader::Unknown,
            },
        }
    }
    /// Locate the node-bearing relation of a fact.
    fn fact_relation_key(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
    ) -> Option<ProjectedFactKey> {
        let fact = program.facts.get(slot.0)?;
        let key_col = fact.key_column?;
        if self.file.read_in_part().contains(&fact.relation) {
            return None;
        }
        Some(ProjectedFactKey {
            relation: fact.relation,
            key_col,
        })
    }
    /// Reuse a value index to gather matching positions.
    fn fact_filtered_nodes(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        filter: &FactColumnFilter,
        eval: &mut WitnessEvalState,
    ) -> DomainMemoAnswer {
        let Some(ProjectedFactKey { relation, key_col }) = self.fact_relation_key(program, slot)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let cache_key = FactColumnKey {
            slot,
            column: filter.column,
        };
        let end = PosLink(LITERAL_LIST_END);
        let index = match eval.fact_index.columns.entry(cache_key) {
            Entry::Occupied(occupied) => occupied.into_mut(),
            Entry::Vacant(vacant) => {
                let reader = match self.fact_reader(relation) {
                    CachedFactReader::Empty => {
                        return DomainMemoAnswer::exact(WitnessBitMask::default());
                    }
                    CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
                    CachedFactReader::Rows(reader) => reader,
                };
                let row_count = usize::from(reader.rows());
                if u32::try_from(row_count).is_err() {
                    return DomainMemoAnswer::Unconstrained;
                }
                let key_cursor = reader.column(key_col);
                let val_cursor = reader.column(filter.column);
                let mut built = FactColumnIndex {
                    heads: FxHashMap::default(),
                    previous: Vec::with_capacity(row_count),
                    positions: Vec::with_capacity(row_count),
                };
                let push_row = |col_idx: &mut FactColumnIndex,
                                key_word: CellWord,
                                val_word: CellWord| {
                    let stored = match u32::try_from(u64::from(key_word)) {
                        Ok(pos_u32) if pos_u32 < MAX_FACT_BITMASK_KEY => Position::from(pos_u32),
                        Ok(_) | Err(_) => Position::from(MAX_FACT_BITMASK_KEY),
                    };
                    let idx_u32 =
                        u32::try_from(col_idx.positions.len()).unwrap_or(LITERAL_LIST_END);
                    let prev = col_idx
                        .heads
                        .insert(IndexedWord(u64::from(val_word)), PosLink(idx_u32))
                        .unwrap_or(end);
                    col_idx.previous.push(prev);
                    col_idx.positions.push(stored);
                };
                match (key_cursor.direct_slice(), val_cursor.direct_slice()) {
                    (DirectSlice::Contiguous(keys), DirectSlice::Contiguous(vals)) => {
                        if keys.len() < row_count || vals.len() < row_count {
                            return DomainMemoAnswer::Unconstrained;
                        }
                        for (&key_word, &val_word) in keys.iter().zip(vals.iter()).take(row_count) {
                            push_row(&mut built, key_word, val_word);
                        }
                    }
                    (DirectSlice::Contiguous(_) | DirectSlice::Translated, _) => {
                        for row_idx in 0_usize..row_count {
                            let Some(row) = row_number(Count::from(row_idx)) else {
                                return DomainMemoAnswer::Unconstrained;
                            };
                            push_row(&mut built, key_cursor.at(row), val_cursor.at(row));
                        }
                    }
                }
                vacant.insert(built)
            }
        };
        let mut mask = WitnessBitMask::default();
        for &lit in &filter.literals {
            let mut cursor = index
                .heads
                .get(&IndexedWord(u64::from(u32::from(lit))))
                .copied()
                .unwrap_or(end);
            while cursor != end {
                let idx = usize::try_from(cursor.0).unwrap_or(usize::MAX);
                let Some(&pos) = index.positions.get(idx) else {
                    break;
                };
                if u32::from(pos) >= MAX_FACT_BITMASK_KEY {
                    return DomainMemoAnswer::Unconstrained;
                }
                mask.extend([pos]);
                cursor = index.previous.get(idx).copied().unwrap_or(end);
            }
        }
        DomainMemoAnswer::exact(mask)
    }
    /// Collect node identities without certifying an incomplete mask.
    fn matching_nodes(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        test: NodeDomainPredicate,
        eval: &mut WitnessEvalState,
    ) -> DomainMemoAnswer {
        let Some(ProjectedFactKey { relation, key_col }) = self.fact_relation_key(program, slot)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let matcher = if let NodeDomainPredicate::Pattern(_, pattern, polarity) = test {
            let Some(compiled) = program.patterns.get(pattern.0) else {
                return DomainMemoAnswer::Unconstrained;
            };
            if matches!(compiled.outcome, CompiledOutcome::Refused) {
                return DomainMemoAnswer::Unconstrained;
            }
            Some(CompiledWordMatcher {
                prepared: PreparedTagProbe::from((
                    &mut eval.tag_cache,
                    program.scope_tag,
                    Count::from(pattern.0),
                )),
                polarity,
                pattern: compiled,
            })
        } else {
            None
        };
        let reader = match self.fact_reader(relation) {
            CachedFactReader::Empty => return DomainMemoAnswer::exact(WitnessBitMask::default()),
            CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
            CachedFactReader::Rows(reader) => reader,
        };
        let values = match test {
            NodeDomainPredicate::All => None,
            NodeDomainPredicate::Pattern(column, _, _) => Some(reader.column(column)),
            NodeDomainPredicate::Scalar(column, scalar) => {
                if scalar_kind_matches(reader.kind(column), scalar) == Presence::Absent {
                    return DomainMemoAnswer::Unconstrained;
                }
                Some(reader.column(column))
            }
        };
        let keys = reader.column(key_col);
        let direct = keys.direct_slice();
        let mut mask = WitnessBitMask::default();
        let mut last: Option<LastWordHit> = None;
        for idx in 0..usize::from(reader.rows()) {
            let Some(row) = row_number(Count::from(idx)) else {
                return DomainMemoAnswer::Unconstrained;
            };
            if let Some(values) = &values {
                let cell = values.at(row);
                if let Some(matcher) = matcher {
                    let Ok(raw) = u32::try_from(u64::from(cell)) else {
                        return DomainMemoAnswer::Unconstrained;
                    };
                    let word = TextId::from(raw);
                    let hit = match last {
                        Some(prev) if prev.word == word => prev.hit,
                        Some(_) | None => {
                            let hit = self.match_compiled_word_in_cache(
                                matcher,
                                word,
                                &mut eval.tag_cache,
                            );
                            last = Some(LastWordHit { word, hit });
                            hit
                        }
                    };
                    match hit {
                        PatternMatch::Unknown => return DomainMemoAnswer::Unconstrained,
                        PatternMatch::Misses => continue,
                        PatternMatch::Matches => {}
                    }
                } else if let NodeDomainPredicate::Scalar(_, scalar) = test
                    && fact_scalar_holds(cell, scalar) == Presence::Absent
                {
                    continue;
                } else {
                    // A matching scalar contributes its node key below.
                }
            }
            let key = match direct {
                DirectSlice::Contiguous(slice) => slice.get(idx).copied(),
                DirectSlice::Translated => Some(keys.at(row)),
            };
            let Some(Ok(pos)) = key.map(|value| u32::try_from(u64::from(value))) else {
                return DomainMemoAnswer::Unconstrained;
            };
            if pos >= MAX_FACT_BITMASK_KEY {
                return DomainMemoAnswer::Unconstrained;
            }
            mask.extend([Position::from(pos)]);
        }
        DomainMemoAnswer::exact(mask)
    }
    /// Test a retained dictionary against this pattern.
    fn match_unique_words(
        &self,
        matcher: CompiledWordMatcher<'_>,
        words: &[TextId],
        tag_cache: &mut TagSlotTable,
    ) -> NeedMemoAnswer {
        for &word in words {
            if self.match_compiled_word_in_cache(matcher, word, tag_cache) != PatternMatch::Misses {
                return NeedMemoAnswer::MayHold;
            }
        }
        NeedMemoAnswer::Empty
    }
    // A first hit can stop immediately. On the second scan, keep gathering distinct
    // identifiers so that later predicates can reuse the complete column.
    /// Read a column once and retain a complete dictionary on demand.
    fn scan_words(
        &self,
        target: FactWordTarget<'_>,
        cache_key: FactColumnKey,
        mode: ScanPolicy,
        matcher: CompiledWordMatcher<'_>,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer {
        let cache = &mut eval.fact_words;
        cache.unique_scratch.clear();
        let mut uncacheable = mode == ScanPolicy::Direct;
        let mut found = false;
        let mut last = None;
        let mut malformed = false;
        let mut visit = |cell: ScreenWord<'_>| {
            let hit = match cell {
                ScreenWord::Unknown => {
                    malformed = true;
                    return true;
                }
                ScreenWord::Known(word) => {
                    if mode == ScanPolicy::Direct {
                        if last == Some(word) {
                            return false;
                        }
                        last = Some(word);
                    } else {
                        match mark_seen_word(&mut cache.seen, &mut cache.unique_scratch, word) {
                            SeenMark::Duplicate => return false,
                            SeenMark::Fresh => {}
                            SeenMark::OutOfRange => uncacheable = true,
                        }
                    }
                    if found {
                        return false;
                    }
                    self.match_compiled_word_in_cache(matcher, word, &mut eval.tag_cache)
                }
                ScreenWord::Text(raw) => {
                    uncacheable = true;
                    self.owner.patterns.match_bytes_direct(
                        target.program,
                        target.pattern,
                        raw,
                        matcher.polarity,
                    )
                }
            };
            found |= hit != PatternMatch::Misses;
            found && (uncacheable || mode != ScanPolicy::Complete)
        };
        let stopped = match self.file.word_column(target.relation, target.column) {
            Facts::Rows(mut cells) => cells.any(visit),
            Facts::Unknown => match self.fact_reader(target.relation) {
                CachedFactReader::Unknown => return NeedMemoAnswer::MayHold,
                CachedFactReader::Empty => false,
                CachedFactReader::Rows(reader) => {
                    let cursor = reader.column(target.column);
                    let words = cursor.direct_slice();
                    (0..usize::from(reader.rows())).any(|idx| {
                        let cell = match words {
                            DirectSlice::Contiguous(slice) => slice.get(idx).copied(),
                            DirectSlice::Translated => {
                                row_number(Count::from(idx)).map(|row| cursor.at(row))
                            }
                        };
                        let Some(Ok(raw)) = cell.map(|value| u32::try_from(u64::from(value)))
                        else {
                            return visit(ScreenWord::Unknown);
                        };
                        visit(ScreenWord::Known(TextId::from(raw)))
                    })
                }
            },
        };
        clear_seen_words(&mut cache.seen, &cache.unique_scratch);
        if mode != ScanPolicy::Direct {
            let state = if malformed {
                FactColumnWords::AlwaysMayHold
            } else if uncacheable {
                FactColumnWords::Uncacheable
            } else if stopped {
                FactColumnWords::SeenOnce
            } else {
                FactColumnWords::CompleteKnown(cache.unique_scratch.as_slice().into())
            };
            let _previous = cache.columns.insert(cache_key, state);
        }
        cache.unique_scratch.clear();
        if found || malformed {
            NeedMemoAnswer::MayHold
        } else {
            NeedMemoAnswer::Empty
        }
    }
    /// Choose between a retained dictionary and a new scan.
    fn eval_fact_column_need(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        pattern: PatternSlot,
        polarity: Polarity,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer {
        let Some(fact) = program.facts.get(slot.0) else {
            return NeedMemoAnswer::MayHold;
        };
        if self.file.read_in_part().contains(&fact.relation) {
            return NeedMemoAnswer::MayHold;
        }
        let Some(compiled_pat) = program.patterns.get(pattern.0) else {
            return NeedMemoAnswer::MayHold;
        };
        if matches!(compiled_pat.outcome, CompiledOutcome::Refused) {
            return NeedMemoAnswer::MayHold;
        }
        let matcher = CompiledWordMatcher {
            prepared: PreparedTagProbe::from((
                &mut eval.tag_cache,
                program.scope_tag,
                Count::from(pattern.0),
            )),
            polarity,
            pattern: compiled_pat,
        };
        let target = FactWordTarget {
            program,
            pattern,
            relation: fact.relation,
            column,
        };
        let cache_key = FactColumnKey { slot, column };
        let collect_full = match eval.fact_words.columns.get(&cache_key) {
            Some(FactColumnWords::CompleteKnown(words)) => {
                return self.match_unique_words(matcher, words, &mut eval.tag_cache);
            }
            Some(FactColumnWords::AlwaysMayHold) => return NeedMemoAnswer::MayHold,
            Some(FactColumnWords::Uncacheable) => ScanPolicy::Direct,
            Some(FactColumnWords::SeenOnce) => ScanPolicy::Complete,
            None => ScanPolicy::First,
        };
        self.scan_words(target, cache_key, collect_full, matcher, eval)
    }
}
impl<P: WordPatternsServicePort, I: Instruments, F: ScreenFileServicePort>
    FactWordsSessionServicePort for FactWordsReader<'_, FactWordsService<P, I>, F>
{
    fn match_compiled_word_in_cache(
        &self,
        matcher: CompiledWordMatcher<'_>,
        word: TextId,

        tag_cache: &mut TagSlotTable,
    ) -> PatternMatch {
        let prepared = matcher.prepared;
        let slot = prepared.predicate.and_then(|tag| {
            let idx = (usize::from(prepared.base_hash)
                ^ usize::try_from(u32::from(word)).unwrap_or(0_usize))
                & TAG_CACHE_MASK;
            tag_cache.slots.get_mut(idx).map(|entry| (tag, entry))
        });
        let verdict = match slot {
            Some((tag, entry))
                if entry.scope == prepared.scope
                    && entry.predicate == tag
                    && entry.subject == word =>
            {
                entry.outcome
            }
            other => {
                let bytes = self.file.word_text(word);
                let computed = match self
                    .owner
                    .patterns
                    .test_pattern(matcher.pattern, TextBytes::from(bytes.as_ref()))
                {
                    PatternMatch::Matches => SlotVerdict::Matches,
                    PatternMatch::Misses => SlotVerdict::Misses,
                    PatternMatch::Unknown => return PatternMatch::Unknown,
                };
                if let Some((predicate, entry)) = other {
                    *entry = TaggedSlot {
                        scope: prepared.scope,
                        predicate,
                        subject: word,
                        outcome: computed,
                    };
                }
                computed
            }
        };
        match (verdict, matcher.polarity) {
            (SlotVerdict::Matches, Polarity::Positive) => PatternMatch::Matches,
            (SlotVerdict::Misses, Polarity::Positive) => PatternMatch::Misses,
        }
    }
    fn probe_fact_exists(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        eval: &mut WitnessEvalState,
    ) -> FactSlotStatus {
        if let Some(&cached) = eval.fact_status.get(slot.0)
            && cached != FactSlotStatus::Unread
        {
            return cached;
        }
        let Some(fact) = program.facts.get(slot.0) else {
            return FactSlotStatus::Unknown;
        };
        let status = if self.file.read_in_part().contains(&fact.relation) {
            FactSlotStatus::Unknown
        } else {
            match self.file.rows_known(fact.relation) {
                RowsKnown::Rows => FactSlotStatus::Occupied,
                RowsKnown::NoRows => FactSlotStatus::Empty,
                RowsKnown::Unknown => match self.file.facts(fact.relation) {
                    Facts::Unknown => FactSlotStatus::Unknown,
                    Facts::Rows(reader) if usize::from(reader.rows()) == 0_usize => {
                        FactSlotStatus::Empty
                    }
                    Facts::Rows(_) => FactSlotStatus::Occupied,
                },
            }
        };
        if let Some(entry) = eval.fact_status.get_mut(slot.0) {
            *entry = status;
        }
        status
    }
    fn eval_fact_column_scalar(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        test: FactScalarTest,
    ) -> NeedMemoAnswer {
        let Some(fact) = program.facts.get(slot.0) else {
            return NeedMemoAnswer::MayHold;
        };
        if self.file.read_in_part().contains(&fact.relation) {
            return NeedMemoAnswer::MayHold;
        }
        let reader = match self.fact_reader(fact.relation) {
            CachedFactReader::Empty => return NeedMemoAnswer::Empty,
            CachedFactReader::Unknown => return NeedMemoAnswer::MayHold,
            CachedFactReader::Rows(reader) => reader,
        };
        if scalar_kind_matches(reader.kind(column), test) == Presence::Absent {
            return NeedMemoAnswer::MayHold;
        }
        let cursor = reader.column(column);
        let words = cursor.direct_slice();
        for idx in 0..usize::from(reader.rows()) {
            let cell = match words {
                DirectSlice::Contiguous(slice) => slice.get(idx).copied(),
                DirectSlice::Translated => row_number(Count::from(idx)).map(|row| cursor.at(row)),
            };
            if cell.is_none_or(|cell| fact_scalar_holds(cell, test) == Presence::Present) {
                return NeedMemoAnswer::MayHold;
            }
        }
        NeedMemoAnswer::Empty
    }
    fn eval_fact_domain(
        &self,
        program: &WitnessProgram,
        domain: &ScreenDomain,
        eval: &mut WitnessEvalState,
    ) -> DomainMemoAnswer {
        match domain {
            ScreenDomain::Fact {
                slot,
                filter: Some(col_filter),
            } => self.fact_filtered_nodes(program, *slot, col_filter, eval),
            ScreenDomain::Fact { slot, filter: None } => {
                self.matching_nodes(program, *slot, NodeDomainPredicate::All, eval)
            }
            ScreenDomain::FactMatching {
                slot,
                column,
                pattern,
                polarity,
            } => self.matching_nodes(
                program,
                *slot,
                NodeDomainPredicate::Pattern(*column, *pattern, *polarity),
                eval,
            ),
            ScreenDomain::FactScalar { slot, column, test } => self.matching_nodes(
                program,
                *slot,
                NodeDomainPredicate::Scalar(*column, *test),
                eval,
            ),
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Both { .. }
            | ScreenDomain::Either { .. }
            | ScreenDomain::Parents(_)
            | ScreenDomain::Children(_) => DomainMemoAnswer::Unconstrained,
        }
    }
    fn eval_syntax_matches(
        &self,
        program: &WitnessProgram,
        pattern_slot: PatternSlot,
        polarity: Polarity,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer {
        if self.file.complete().words != ProjectionCoverage::Complete {
            return NeedMemoAnswer::MayHold;
        }
        let PositionWords::Projected(words) = self.file.words() else {
            return NeedMemoAnswer::MayHold;
        };
        let Some(pattern) = program.patterns.get(pattern_slot.0) else {
            return NeedMemoAnswer::MayHold;
        };
        if matches!(pattern.outcome, CompiledOutcome::Refused) {
            return NeedMemoAnswer::MayHold;
        }
        let matcher = CompiledWordMatcher {
            prepared: PreparedTagProbe::from((
                &mut eval.tag_cache,
                program.scope_tag,
                Count::from(pattern_slot.0),
            )),
            polarity,
            pattern,
        };
        let tag_cache = &mut eval.tag_cache;
        let distinct = &mut eval.distinct_words;
        for &word in &distinct.unique {
            if self.match_compiled_word_in_cache(matcher, word, tag_cache) != PatternMatch::Misses {
                return NeedMemoAnswer::MayHold;
            }
        }
        for word in (RemainingWords {
            scan: distinct,
            column: words,
        }) {
            if self.match_compiled_word_in_cache(matcher, word, tag_cache) != PatternMatch::Misses {
                return NeedMemoAnswer::MayHold;
            }
        }
        NeedMemoAnswer::Empty
    }
    fn evaluate(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        check: PatternCheck,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer {
        let start = self
            .owner
            .instruments
            .enter(ScreenPoint::ChecksFactWords.into());
        let answer =
            self.eval_fact_column_need(program, slot, column, check.slot, check.polarity, eval);
        // Count the surviving predicate here, before independent domain checks can reject it.
        self.owner.instruments.leave(
            start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::from(answer == NeedMemoAnswer::MayHold)),
            }],
        );
        answer
    }
}
