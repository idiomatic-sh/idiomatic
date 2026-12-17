//! Fact-backed predicates and text evaluation using the caller-selected comparator.
use super::interface::{FactWordsServicePort, FactWordsSessionServicePort};
use crate::screen::concepts::compile::types::{
    FactColumnFilter, FactScalarTest, FactSlot, FlagTarget, PatternSlot, Polarity, ScreenDomain,
    WitnessProgram,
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
    WordMatch, WordScan,
};
use core::ops::ControlFlow;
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
fn row_number(idx: Count) -> Option<RowNumber> {
    let Ok(val) = u32::try_from(usize::from(idx)) else {
        return None;
    };
    Some(RowNumber::from(val))
}

pub(crate) enum CachedFactReader<R> {
    Empty,
    Rows(R),
    Unknown,
}

struct FactKeyColumn {
    relation: Relation,
    key_col: ColumnNumber,
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum SeenMark {
    Fresh,
    Duplicate,
    OutOfRange,
}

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

#[derive(Clone, Copy)]
struct FactWordTarget {
    relation: Relation,
    column: ColumnNumber,
    pattern: PatternSlot,
    polarity: Polarity,
}

/// Compiled pattern policy and recorder, lent to the current file.
pub(super) struct FactWordsService<P, I, F = ()> {
    patterns: P,
    instruments: I,
    file: F,
}
impl<P: WordPatternsServicePort, I: Instruments> FactWordsService<P, I> {
    /// Bind the pattern policy and recorder.
    pub(super) fn new(patterns: P, instruments: I) -> Self {
        Self {
            patterns,
            instruments,
            file: (),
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
        = FactWordsService<&'a P, &'a I, &'a F>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
}
impl<'a, W: FactWordsServicePort, F> From<(&'a W, F)>
    for FactWordsService<&'a W::Patterns, &'a W::Recorder, F>
{
    fn from((owner, file): (&'a W, F)) -> Self {
        Self {
            patterns: owner.patterns(),
            instruments: owner.instruments(),
            file,
        }
    }
}
impl<P: WordPatternsServicePort, I: Instruments, F: ScreenFileServicePort>
    FactWordsService<&P, &I, &F>
{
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
    fn fact_relation_key(&self, program: &WitnessProgram, slot: FactSlot) -> Option<FactKeyColumn> {
        let fact = program.facts.get(slot.0)?;
        let key_col = fact.key_column?;
        if self.file.read_in_part().contains(&fact.relation) {
            return None;
        }
        Some(FactKeyColumn {
            relation: fact.relation,
            key_col,
        })
    }
    fn fact_filtered_nodes(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        filter: &FactColumnFilter,
        eval: &mut WitnessEvalState,
    ) -> DomainMemoAnswer {
        let Some(FactKeyColumn { relation, key_col }) = self.fact_relation_key(program, slot)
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
                        for (&key_word, &val_word) in keys.iter().zip(vals.iter()).take(row_count) {
                            push_row(&mut built, key_word, val_word);
                        }
                    }
                    (DirectSlice::Contiguous(_) | DirectSlice::Translated, _) => {
                        for row_idx in 0_usize..row_count {
                            if let Some(row) = row_number(Count::from(row_idx)) {
                                push_row(&mut built, key_cursor.at(row), val_cursor.at(row));
                            }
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
    fn fact_matching_nodes(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        pattern: PatternSlot,
        polarity: Polarity,
        eval: &mut WitnessEvalState,
    ) -> DomainMemoAnswer {
        let Some(FactKeyColumn { relation, key_col }) = self.fact_relation_key(program, slot)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let Some(compiled_pat) = program.patterns.get(pattern.0) else {
            return DomainMemoAnswer::Unconstrained;
        };
        if matches!(compiled_pat.outcome, CompiledOutcome::Refused) {
            return DomainMemoAnswer::Unconstrained;
        }
        let reader = match self.fact_reader(relation) {
            CachedFactReader::Empty => return DomainMemoAnswer::exact(WitnessBitMask::default()),
            CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
            CachedFactReader::Rows(reader) => reader,
        };
        let matcher = CompiledWordMatcher {
            prepared: PreparedTagProbe::from((
                &mut eval.tag_cache,
                program.scope_tag,
                Count::from(pattern.0),
            )),
            polarity,
            pattern: compiled_pat,
        };
        let (key_cur, val_cur) = (reader.column(key_col), reader.column(column));
        let mut mask = WitnessBitMask::default();
        let mut last: Option<LastWordHit> = None;
        for row_idx in 0_usize..usize::from(reader.rows()) {
            let Some(row) = row_number(Count::from(row_idx)) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let Ok(word_u32) = u32::try_from(u64::from(val_cur.at(row))) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let word = TextId::from(word_u32);
            let hit = match last {
                Some(prev) if prev.word == word => prev.hit,
                Some(_) | None => {
                    let computed =
                        self.match_compiled_word_in_cache(matcher, word, &mut eval.tag_cache);
                    last = Some(LastWordHit {
                        word,
                        hit: computed,
                    });
                    computed
                }
            };
            match hit {
                PatternMatch::Unknown => return DomainMemoAnswer::Unconstrained,
                PatternMatch::Misses => {}
                PatternMatch::Matches => {
                    let Ok(pos_u32) = u32::try_from(u64::from(key_cur.at(row))) else {
                        return DomainMemoAnswer::Unconstrained;
                    };
                    if pos_u32 >= MAX_FACT_BITMASK_KEY {
                        return DomainMemoAnswer::Unconstrained;
                    }
                    mask.extend([Position::from(pos_u32)]);
                }
            }
        }
        DomainMemoAnswer::exact(mask)
    }
    fn fact_scalar_nodes(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        test: FactScalarTest,
    ) -> DomainMemoAnswer {
        let Some(FactKeyColumn { relation, key_col }) = self.fact_relation_key(program, slot)
        else {
            return DomainMemoAnswer::Unconstrained;
        };
        let reader = match self.fact_reader(relation) {
            CachedFactReader::Empty => return DomainMemoAnswer::exact(WitnessBitMask::default()),
            CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
            CachedFactReader::Rows(reader) => reader,
        };
        if scalar_kind_matches(reader.kind(column), test) == Presence::Absent {
            return DomainMemoAnswer::Unconstrained;
        }
        let (key_cur, val_cur) = (reader.column(key_col), reader.column(column));
        let mut mask = WitnessBitMask::default();
        for row_idx in 0_usize..usize::from(reader.rows()) {
            let Some(row) = row_number(Count::from(row_idx)) else {
                return DomainMemoAnswer::Unconstrained;
            };
            if fact_scalar_holds(val_cur.at(row), test) == Presence::Present {
                let Ok(pos_u32) = u32::try_from(u64::from(key_cur.at(row))) else {
                    return DomainMemoAnswer::Unconstrained;
                };
                if pos_u32 >= MAX_FACT_BITMASK_KEY {
                    return DomainMemoAnswer::Unconstrained;
                }
                mask.extend([Position::from(pos_u32)]);
            }
        }
        DomainMemoAnswer::exact(mask)
    }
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
    fn eval_fact_column_need_uncached(
        &self,
        program: &WitnessProgram,
        target: FactWordTarget,
        matcher: CompiledWordMatcher<'_>,
        tag_cache: &mut TagSlotTable,
    ) -> NeedMemoAnswer {
        let mut last: Option<LastWordHit> = None;
        let scan = match self.file.word_column(target.relation, target.column) {
            Facts::Unknown => WordScan::Unknown,
            Facts::Rows(mut cells) => {
                if cells.any(|cell| {
                    let mut test = |cell| {
                        let hit = match cell {
                            ScreenWord::Known(word_id) => match last {
                                Some(prev) if prev.word == word_id => prev.hit,
                                Some(_) | None => {
                                    let computed = self
                                        .match_compiled_word_in_cache(matcher, word_id, tag_cache);
                                    last = Some(LastWordHit {
                                        word: word_id,
                                        hit: computed,
                                    });
                                    computed
                                }
                            },
                            ScreenWord::Text(raw) => self.patterns.match_bytes_direct(
                                program,
                                target.pattern,
                                raw,
                                target.polarity,
                            ),
                        };
                        match hit {
                            PatternMatch::Matches | PatternMatch::Unknown => WordMatch::Matches,
                            PatternMatch::Misses => WordMatch::Misses,
                        }
                    };
                    test(cell) == WordMatch::Matches
                }) {
                    WordScan::Matched
                } else {
                    WordScan::NoneMatched
                }
            }
        };
        match scan {
            WordScan::NoneMatched => NeedMemoAnswer::Empty,
            WordScan::Matched => NeedMemoAnswer::MayHold,
            WordScan::Unknown => match self.fact_reader(target.relation) {
                CachedFactReader::Empty => NeedMemoAnswer::Empty,
                CachedFactReader::Unknown => NeedMemoAnswer::MayHold,
                CachedFactReader::Rows(reader) => {
                    let hit = {
                        let cursor = reader.column(target.column);
                        let rows = usize::from(reader.rows());
                        let words = cursor.direct_slice();
                        (0_usize..rows)
                            .filter_map(|index| match words {
                                DirectSlice::Contiguous(slice) => slice.get(index).copied(),
                                DirectSlice::Translated => {
                                    Some(cursor.at(RowNumber::from(
                                        u32::try_from(index).unwrap_or(u32::MAX),
                                    )))
                                }
                            })
                            .try_for_each(|cell| {
                                let Ok(word_u32) = u32::try_from(u64::from(cell)) else {
                                    return ControlFlow::Break(());
                                };
                                let word = TextId::from(word_u32);
                                let res = match last {
                                    Some(prev) if prev.word == word => prev.hit,
                                    Some(_) | None => {
                                        let computed = self
                                            .match_compiled_word_in_cache(matcher, word, tag_cache);
                                        last = Some(LastWordHit {
                                            word,
                                            hit: computed,
                                        });
                                        computed
                                    }
                                };
                                if matches!(res, PatternMatch::Matches | PatternMatch::Unknown) {
                                    ControlFlow::Break(())
                                } else {
                                    ControlFlow::Continue(())
                                }
                            })
                    };
                    if hit.is_break() {
                        NeedMemoAnswer::MayHold
                    } else {
                        NeedMemoAnswer::Empty
                    }
                }
            },
        }
    }
    fn eval_fact_column_need_from_reader(
        &self,
        relation: Relation,
        column: ColumnNumber,
        cache_key: FactColumnKey,
        collect_full: Presence,
        matcher: CompiledWordMatcher<'_>,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer {
        match self.fact_reader(relation) {
            CachedFactReader::Empty => {
                let _old = eval
                    .fact_words
                    .columns
                    .insert(cache_key, FactColumnWords::CompleteKnown(Box::new([])));
                NeedMemoAnswer::Empty
            }
            CachedFactReader::Unknown => NeedMemoAnswer::MayHold,
            CachedFactReader::Rows(reader) => {
                let mut saw_non_u32 = Presence::Absent;
                let mut uncacheable = Presence::Absent;
                let mut found = Presence::Absent;
                eval.fact_words.unique_scratch.clear();
                let outcome = {
                    let cursor = reader.column(column);
                    let rows = usize::from(reader.rows());
                    let words = cursor.direct_slice();
                    (0_usize..rows)
                        .filter_map(|index| match words {
                            DirectSlice::Contiguous(slice) => slice.get(index).copied(),
                            DirectSlice::Translated => Some(
                                cursor
                                    .at(RowNumber::from(u32::try_from(index).unwrap_or(u32::MAX))),
                            ),
                        })
                        .try_for_each(|cell| {
                            let Ok(word_u32) = u32::try_from(u64::from(cell)) else {
                                saw_non_u32 = Presence::Present;
                                return ControlFlow::Break(());
                            };
                            let word = TextId::from(word_u32);
                            let should_test = match mark_seen_word(
                                &mut eval.fact_words.seen,
                                &mut eval.fact_words.unique_scratch,
                                word,
                            ) {
                                SeenMark::Fresh => Presence::Present,
                                SeenMark::Duplicate => Presence::Absent,
                                SeenMark::OutOfRange => {
                                    uncacheable = Presence::Present;
                                    Presence::Present
                                }
                            };
                            if should_test == Presence::Present && found == Presence::Absent {
                                let res = self.match_compiled_word_in_cache(
                                    matcher,
                                    word,
                                    &mut eval.tag_cache,
                                );
                                if matches!(res, PatternMatch::Matches | PatternMatch::Unknown) {
                                    found = Presence::Present;
                                    if collect_full == Presence::Absent
                                        || uncacheable == Presence::Present
                                    {
                                        return ControlFlow::Break(());
                                    }
                                }
                            }
                            ControlFlow::Continue(())
                        })
                };
                clear_seen_words(&mut eval.fact_words.seen, &eval.fact_words.unique_scratch);
                if saw_non_u32 == Presence::Present {
                    eval.fact_words.unique_scratch.clear();
                    let _old = eval
                        .fact_words
                        .columns
                        .insert(cache_key, FactColumnWords::AlwaysMayHold);
                    return NeedMemoAnswer::MayHold;
                }
                let state = if uncacheable == Presence::Present {
                    FactColumnWords::Uncacheable
                } else if outcome.is_break() {
                    FactColumnWords::SeenOnce
                } else {
                    FactColumnWords::CompleteKnown(eval.fact_words.unique_scratch.as_slice().into())
                };
                eval.fact_words.unique_scratch.clear();
                let _old = eval.fact_words.columns.insert(cache_key, state);
                if found == Presence::Present {
                    NeedMemoAnswer::MayHold
                } else {
                    NeedMemoAnswer::Empty
                }
            }
        }
    }
    fn scan_any_word_into_cache(
        &self,
        program: &WitnessProgram,
        target: FactWordTarget,
        cache_key: FactColumnKey,
        collect_full: Presence,
        matcher: CompiledWordMatcher<'_>,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer {
        eval.fact_words.unique_scratch.clear();
        let mut uncacheable = Presence::Absent;
        let mut found = Presence::Absent;
        let mut test = |cell| match cell {
            ScreenWord::Known(word_id) => {
                let should_test = match mark_seen_word(
                    &mut eval.fact_words.seen,
                    &mut eval.fact_words.unique_scratch,
                    word_id,
                ) {
                    SeenMark::Fresh => Presence::Present,
                    SeenMark::Duplicate => Presence::Absent,
                    SeenMark::OutOfRange => {
                        uncacheable = Presence::Present;
                        Presence::Present
                    }
                };
                if should_test == Presence::Present && found == Presence::Absent {
                    let hit =
                        self.match_compiled_word_in_cache(matcher, word_id, &mut eval.tag_cache);
                    if matches!(hit, PatternMatch::Matches | PatternMatch::Unknown) {
                        found = Presence::Present;
                        if collect_full == Presence::Absent || uncacheable == Presence::Present {
                            return WordMatch::Matches;
                        }
                    }
                }
                WordMatch::Misses
            }
            ScreenWord::Text(raw) => {
                uncacheable = Presence::Present;
                let hit =
                    self.patterns
                        .match_bytes_direct(program, target.pattern, raw, target.polarity);
                if matches!(hit, PatternMatch::Matches | PatternMatch::Unknown) {
                    found = Presence::Present;
                    WordMatch::Matches
                } else {
                    WordMatch::Misses
                }
            }
        };
        let scan = match self.file.word_column(target.relation, target.column) {
            Facts::Unknown => WordScan::Unknown,
            Facts::Rows(mut cells) => {
                if cells.any(|cell| test(cell) == WordMatch::Matches) {
                    WordScan::Matched
                } else {
                    WordScan::NoneMatched
                }
            }
        };
        clear_seen_words(&mut eval.fact_words.seen, &eval.fact_words.unique_scratch);
        match scan {
            WordScan::Matched => {
                eval.fact_words.unique_scratch.clear();
                let state = if uncacheable == Presence::Present {
                    FactColumnWords::Uncacheable
                } else {
                    FactColumnWords::SeenOnce
                };
                let _old = eval.fact_words.columns.insert(cache_key, state);
                NeedMemoAnswer::MayHold
            }
            WordScan::NoneMatched => {
                let state = if uncacheable == Presence::Present {
                    FactColumnWords::Uncacheable
                } else {
                    FactColumnWords::CompleteKnown(eval.fact_words.unique_scratch.as_slice().into())
                };
                eval.fact_words.unique_scratch.clear();
                let _old = eval.fact_words.columns.insert(cache_key, state);
                if found == Presence::Present {
                    NeedMemoAnswer::MayHold
                } else {
                    NeedMemoAnswer::Empty
                }
            }
            WordScan::Unknown => {
                eval.fact_words.unique_scratch.clear();
                self.eval_fact_column_need_from_reader(
                    target.relation,
                    target.column,
                    cache_key,
                    collect_full,
                    matcher,
                    eval,
                )
            }
        }
    }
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
            relation: fact.relation,
            column,
            pattern,
            polarity,
        };
        let cache_key = FactColumnKey { slot, column };
        let collect_full = match eval.fact_words.columns.get(&cache_key) {
            Some(FactColumnWords::CompleteKnown(words)) => {
                return self.match_unique_words(matcher, words, &mut eval.tag_cache);
            }
            Some(FactColumnWords::AlwaysMayHold) => return NeedMemoAnswer::MayHold,
            Some(FactColumnWords::Uncacheable) => {
                return self.eval_fact_column_need_uncached(
                    program,
                    target,
                    matcher,
                    &mut eval.tag_cache,
                );
            }
            Some(FactColumnWords::SeenOnce) => Presence::Present,
            None => Presence::Absent,
        };
        self.scan_any_word_into_cache(program, target, cache_key, collect_full, matcher, eval)
    }
}
impl<P: WordPatternsServicePort, I: Instruments, F: ScreenFileServicePort>
    FactWordsSessionServicePort for FactWordsService<&P, &I, &F>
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
        let found = {
            let cursor = reader.column(column);
            let rows = usize::from(reader.rows());
            let words = cursor.direct_slice();
            (0_usize..rows)
                .filter_map(|index| match words {
                    DirectSlice::Contiguous(slice) => slice.get(index).copied(),
                    DirectSlice::Translated => {
                        Some(cursor.at(RowNumber::from(u32::try_from(index).unwrap_or(u32::MAX))))
                    }
                })
                .try_for_each(|cell| {
                    if fact_scalar_holds(cell, test) == Presence::Present {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                })
        };
        if found.is_break() {
            NeedMemoAnswer::MayHold
        } else {
            NeedMemoAnswer::Empty
        }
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
                let Some(FactKeyColumn { relation, key_col }) =
                    self.fact_relation_key(program, *slot)
                else {
                    return DomainMemoAnswer::Unconstrained;
                };
                let reader = match self.fact_reader(relation) {
                    CachedFactReader::Empty => {
                        return DomainMemoAnswer::exact(WitnessBitMask::default());
                    }
                    CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
                    CachedFactReader::Rows(reader) => reader,
                };
                let mut mask = WitnessBitMask::default();
                let outcome = {
                    let cursor = reader.column(key_col);
                    let rows = usize::from(reader.rows());
                    let words = cursor.direct_slice();
                    (0_usize..rows)
                        .filter_map(|index| match words {
                            DirectSlice::Contiguous(slice) => slice.get(index).copied(),
                            DirectSlice::Translated => Some(
                                cursor
                                    .at(RowNumber::from(u32::try_from(index).unwrap_or(u32::MAX))),
                            ),
                        })
                        .try_for_each(|cell| {
                            let Ok(pos_u32) = u32::try_from(u64::from(cell)) else {
                                return ControlFlow::Break(());
                            };
                            if pos_u32 >= MAX_FACT_BITMASK_KEY {
                                return ControlFlow::Break(());
                            }
                            mask.extend([Position::from(pos_u32)]);
                            ControlFlow::Continue(())
                        })
                };
                if outcome.is_break() {
                    DomainMemoAnswer::Unconstrained
                } else {
                    DomainMemoAnswer::exact(mask)
                }
            }
            ScreenDomain::FactMatching {
                slot,
                column,
                pattern,
                polarity,
            } => self.fact_matching_nodes(program, *slot, *column, *pattern, *polarity, eval),
            ScreenDomain::FactScalar { slot, column, test } => {
                self.fact_scalar_nodes(program, *slot, *column, *test)
            }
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
        let start = self.instruments.enter(ScreenPoint::ChecksFactWords.into());
        let answer =
            self.eval_fact_column_need(program, slot, column, check.slot, check.polarity, eval);
        // Count the surviving predicate here, before independent domain checks can reject it.
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::from(answer == NeedMemoAnswer::MayHold)),
            }],
        );
        answer
    }
}
