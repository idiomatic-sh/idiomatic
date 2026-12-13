//! Per-file distinct fact-word caching for `ScreenNeed::FactColumnMatches`.

use super::interface::MatchFactWords;
use crate::screen::concepts::compile::types::{FactSlot, PatternSlot, Polarity, WitnessProgram};
use crate::screen::concepts::evaluate::constants::{BITS_PER_WORD, MAX_FACT_WORD_BITSET_ID};
use crate::screen::concepts::evaluate::types::{
    BitWord, FactColumnKey, FactColumnWords, NeedMemoAnswer, TagSlotTable, WitnessEvalState,
};
use crate::screen::concepts::patterns::service::match_bytes_direct;
use crate::screen::concepts::patterns::types::{CompiledOutcome, PatternMatch};
use crate::screen::concepts::probe::service::{
    CachedFactReader, CompiledWordMatcher, LastWordHit, fact_reader, match_compiled_word_in_cache,
    scan_column_cells,
};
use crate::screen::concepts::probe::types::PatternCheck;
use crate::screen::concepts::tag_probe::interface::TagProbe as _;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{ScreenCount, ScreenPoint, ScreenWord, WordMatch, WordScan};
use instrumentation::{CountAmount, MeasurementCount};
use ryo_symbols::TextId;
use ryo_table::{ColumnNumber, Count, StoredRead as _, TableColumns as _};
use ryo_tree::Presence;

/// Result of attempting to mark a `TextId` in the reusable distinct-word bitset.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeenMark {
    /// Newly discovered word appended to `unique`.
    Fresh,
    /// Word was already observed in this scan.
    Duplicate,
    /// Word identifier exceeded `MAX_FACT_WORD_BITSET_ID`; bypass dense bitset caching.
    OutOfRange,
}

/// Marks `word` in `seen` and appends it to `unique` on first encounter.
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

/// Clears only the words touched by `unique` in `seen`, leaving allocated capacity intact.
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

/// Evaluates `matcher` across a cached deduplicated slice of `TextId`s.
fn match_unique_words<F>(
    matcher: CompiledWordMatcher<'_>,
    words: &[TextId],
    file: &F,
    tag_cache: &mut TagSlotTable,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    for &word in words {
        if match_compiled_word_in_cache(matcher, word, file, tag_cache) != PatternMatch::Misses {
            return NeedMemoAnswer::MayHold;
        }
    }
    NeedMemoAnswer::Empty
}

/// Target relation, column, pattern, and polarity for one fact-word probe.
#[derive(Clone, Copy)]
struct FactWordTarget {
    /// Fact relation probed.
    relation: ryo_relations::Relation,
    /// Column within `relation`.
    column: ColumnNumber,
    /// Pattern slot within `WitnessProgram::patterns`.
    pattern: PatternSlot,
    /// Match polarity.
    polarity: Polarity,
}

/// Evaluates `ScreenNeed::FactColumnMatches` without caching when a column yields raw text or
/// out-of-range word identifiers.
fn eval_fact_column_need_uncached<F>(
    program: &WitnessProgram,
    target: FactWordTarget,
    matcher: CompiledWordMatcher<'_>,
    file: &F,
    tag_cache: &mut TagSlotTable,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    let mut last: Option<LastWordHit> = None;
    let scan = file.any_word(target.relation, target.column, |cell| {
        let hit = match cell {
            ScreenWord::Known(word_id) => match last {
                Some(prev) if prev.word == word_id => prev.hit,
                Some(_) | None => {
                    let computed = match_compiled_word_in_cache(matcher, word_id, file, tag_cache);
                    last = Some(LastWordHit {
                        word: word_id,
                        hit: computed,
                    });
                    computed
                }
            },
            ScreenWord::Text(raw) => {
                match_bytes_direct(program, target.pattern, raw, target.polarity)
            }
        };
        match hit {
            PatternMatch::Matches | PatternMatch::Unknown => WordMatch::Matches,
            PatternMatch::Misses => WordMatch::Misses,
        }
    });
    match scan {
        WordScan::NoneMatched => NeedMemoAnswer::Empty,
        WordScan::Matched => NeedMemoAnswer::MayHold,
        WordScan::Unknown => match fact_reader(file, target.relation) {
            CachedFactReader::Empty => NeedMemoAnswer::Empty,
            CachedFactReader::Unknown => NeedMemoAnswer::MayHold,
            CachedFactReader::Rows(reader) => {
                let hit = scan_column_cells(reader.column(target.column), reader.rows(), |cell| {
                    let Ok(word_u32) = u32::try_from(u64::from(cell)) else {
                        return core::ops::ControlFlow::Break(());
                    };
                    let word = TextId::from(word_u32);
                    let res = match last {
                        Some(prev) if prev.word == word => prev.hit,
                        Some(_) | None => {
                            let computed =
                                match_compiled_word_in_cache(matcher, word, file, tag_cache);
                            last = Some(LastWordHit {
                                word,
                                hit: computed,
                            });
                            computed
                        }
                    };
                    if matches!(res, PatternMatch::Matches | PatternMatch::Unknown) {
                        core::ops::ControlFlow::Break(())
                    } else {
                        core::ops::ControlFlow::Continue(())
                    }
                });
                if hit.is_break() {
                    NeedMemoAnswer::MayHold
                } else {
                    NeedMemoAnswer::Empty
                }
            }
        },
    }
}

/// Evaluates `ScreenNeed::FactColumnMatches` via the lent reader fallback, populating
/// `eval.fact_words` with distinct `TextId`s on a full scan.
fn eval_fact_column_need_from_reader<F>(
    relation: ryo_relations::Relation,
    column: ColumnNumber,
    cache_key: FactColumnKey,
    collect_full: Presence,
    matcher: CompiledWordMatcher<'_>,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    match fact_reader(file, relation) {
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
            let outcome = scan_column_cells(reader.column(column), reader.rows(), |cell| {
                let Ok(word_u32) = u32::try_from(u64::from(cell)) else {
                    saw_non_u32 = Presence::Present;
                    return core::ops::ControlFlow::Break(());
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
                    let res =
                        match_compiled_word_in_cache(matcher, word, file, &mut eval.tag_cache);
                    if matches!(res, PatternMatch::Matches | PatternMatch::Unknown) {
                        found = Presence::Present;
                        if collect_full == Presence::Absent || uncacheable == Presence::Present {
                            return core::ops::ControlFlow::Break(());
                        }
                    }
                }
                core::ops::ControlFlow::Continue(())
            });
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

/// Scan `file.any_word` for `target`, populating `eval.fact_words` with distinct `TextId`s on a full pass.
fn scan_any_word_into_cache<F>(
    program: &WitnessProgram,
    target: FactWordTarget,
    cache_key: FactColumnKey,
    collect_full: Presence,
    matcher: CompiledWordMatcher<'_>,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    eval.fact_words.unique_scratch.clear();
    let mut uncacheable = Presence::Absent;
    let mut found = Presence::Absent;
    let scan = file.any_word(target.relation, target.column, |cell| match cell {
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
                let hit = match_compiled_word_in_cache(matcher, word_id, file, &mut eval.tag_cache);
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
            let hit = match_bytes_direct(program, target.pattern, raw, target.polarity);
            if matches!(hit, PatternMatch::Matches | PatternMatch::Unknown) {
                found = Presence::Present;
                WordMatch::Matches
            } else {
                WordMatch::Misses
            }
        }
    });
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
            eval_fact_column_need_from_reader(
                target.relation,
                target.column,
                cache_key,
                collect_full,
                matcher,
                file,
                eval,
            )
        }
    }
}

/// Evaluates `ScreenNeed::FactColumnMatches` via `any_word` first, caching distinct words per
/// `(slot, column)` across rules in the same file.
#[must_use = "Inspect NeedMemoAnswer to decide whether any fact column cell matches."]
pub(crate) fn eval_fact_column_need<F>(
    program: &WitnessProgram,
    slot: FactSlot,
    column: ColumnNumber,
    pattern: PatternSlot,
    polarity: Polarity,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    let Some(fact) = program.facts.get(slot.0) else {
        return NeedMemoAnswer::MayHold;
    };
    if file.read_in_part().contains(&fact.relation) {
        return NeedMemoAnswer::MayHold;
    }
    let Some(compiled_pat) = program.patterns.get(pattern.0) else {
        return NeedMemoAnswer::MayHold;
    };
    if matches!(compiled_pat.outcome, CompiledOutcome::Refused) {
        return NeedMemoAnswer::MayHold;
    }
    let matcher = CompiledWordMatcher {
        prepared: eval
            .tag_cache
            .prepare(program.scope_tag, Count::from(pattern.0)),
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
            return match_unique_words(matcher, words, file, &mut eval.tag_cache);
        }
        Some(FactColumnWords::AlwaysMayHold) => return NeedMemoAnswer::MayHold,
        Some(FactColumnWords::Uncacheable) => {
            return eval_fact_column_need_uncached(
                program,
                target,
                matcher,
                file,
                &mut eval.tag_cache,
            );
        }
        Some(FactColumnWords::SeenOnce) => Presence::Present,
        None => Presence::Absent,
    };
    scan_any_word_into_cache(
        program,
        target,
        cache_key,
        collect_full,
        matcher,
        file,
        eval,
    )
}

/// Match fact column words only for live, uncached witness needs.
#[derive(Clone, Debug)]
pub(crate) struct FactWordProbe<I> {
    /// Recorder supplied by the witness evaluator.
    instruments: I,
}

impl<I: instrumentation::Instruments> FactWordProbe<I> {
    /// Bind once for the lifetime of the evaluator.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Direct matching for the unmeasured witness pass.
#[derive(Clone, Copy, Debug)]
pub struct DirectFactWords;

impl MatchFactWords for DirectFactWords {
    /// Search one column, using distinct words cached from prior predicates when available.
    fn evaluate<F>(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        check: PatternCheck,
        file: &F,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer
    where
        F: ScreenFile,
    {
        eval_fact_column_need(
            program,
            slot,
            column,
            check.slot,
            check.polarity,
            file,
            eval,
        )
    }
}

impl<I> MatchFactWords for FactWordProbe<I>
where
    I: instrumentation::Instruments,
{
    /// Search one column, using distinct words cached from prior predicates when available.
    fn evaluate<F>(
        &self,
        program: &WitnessProgram,
        slot: FactSlot,
        column: ColumnNumber,
        check: PatternCheck,
        file: &F,
        eval: &mut WitnessEvalState,
    ) -> NeedMemoAnswer
    where
        F: ScreenFile,
    {
        let start = self.instruments.enter(ScreenPoint::ChecksFactWords.into());
        let answer = DirectFactWords.evaluate(program, slot, column, check, file, eval);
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
