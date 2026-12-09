//! Fact existence probes, lazy column value-to-position indexing, and cached pattern tests.

use crate::screen::concepts::compile::types::{
    FactColumnFilter, FactSlot, PatternSlot, Polarity, ScreenDomain, WitnessProgram,
};
use crate::screen::concepts::evaluate::constants::BITS_PER_WORD;
use crate::screen::concepts::evaluate::types::{
    BitHit, DomainMemoAnswer, FactColumnKey, FactSlotStatus, IndexedWord, NeedMemoAnswer,
    SlotVerdict, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::patterns::service::test_pattern;
use crate::screen::concepts::patterns::types::{CompiledOutcome, PatternMatch};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{Facts, RowsKnown, ScreenWord, WordMatch, WordScan};
use rustc_hash::FxHashMap;
use ryo_symbols::{TextBytes, TextId};
use ryo_table::{
    ColumnNumber, ColumnRead as _, Count, Position, RowNumber, StoredRead as _, TableColumns as _,
};
use std::collections::hash_map::Entry;

/// Converts a row index `Count` into `RowNumber` when representable.
fn row_number(idx: Count) -> Option<RowNumber> {
    let Ok(val) = u32::try_from(usize::from(idx)) else {
        return None;
    };
    Some(RowNumber::from(val))
}

/// Evaluates `pattern` against one worker `TextId` using the 4096-slot tagged cache.
#[must_use = "Inspect BitHit to decide whether the cached word satisfies the pattern."]
pub(crate) fn match_word_cached<F>(
    program: &WitnessProgram,
    pattern_slot: PatternSlot,
    word: TextId,
    polarity: Polarity,
    file: &F,
    eval: &mut WitnessEvalState,
) -> BitHit
where
    F: ScreenFile,
{
    let state = program.as_ref();
    let Some(pattern) = state.patterns.get(pattern_slot.0) else {
        return BitHit::Present;
    };
    if matches!(pattern.outcome, CompiledOutcome::Refused) {
        return BitHit::Present;
    }
    let verdict =
        eval.tag_cache.probe(
            state.scope_tag,
            Count::from(pattern_slot.0),
            word,
            || match file.test_text(word, |bytes| match test_pattern(pattern, bytes) {
                PatternMatch::Matches => WordMatch::Matches,
                PatternMatch::Misses | PatternMatch::Unknown => WordMatch::Misses,
            }) {
                WordMatch::Matches => SlotVerdict::Matches,
                WordMatch::Misses => SlotVerdict::Misses,
            },
        );
    match (verdict, polarity) {
        (SlotVerdict::Matches, Polarity::Positive) => BitHit::Present,
        (SlotVerdict::Misses, Polarity::Positive) => BitHit::Absent,
    }
}

/// Evaluates `pattern` directly against raw bytes, bypassing the tagged cache.
#[must_use = "Inspect BitHit to decide whether raw bytes satisfy the pattern."]
pub(crate) fn match_bytes_direct(
    program: &WitnessProgram,
    pattern_slot: PatternSlot,
    bytes: TextBytes<'_>,
    polarity: Polarity,
) -> BitHit {
    let Some(pattern) = program.as_ref().patterns.get(pattern_slot.0) else {
        return BitHit::Present;
    };
    match (test_pattern(pattern, bytes), polarity) {
        (PatternMatch::Unknown, _) | (PatternMatch::Matches, Polarity::Positive) => BitHit::Present,
        (PatternMatch::Misses, Polarity::Positive) => BitHit::Absent,
    }
}

/// Probes whether a fact slot has at least one row, using `read_in_part` and `rows_known` before `facts`.
#[must_use = "Inspect FactSlotStatus to decide whether a relation has rows."]
pub(crate) fn probe_fact_exists<F>(
    program: &WitnessProgram,
    slot: FactSlot,
    file: &F,
    eval: &mut WitnessEvalState,
) -> FactSlotStatus
where
    F: ScreenFile,
{
    if let Some(&cached) = eval.fact_status.get(slot.0)
        && cached != FactSlotStatus::Unread
    {
        return cached;
    }
    let Some(fact) = program.as_ref().facts.get(slot.0) else {
        return FactSlotStatus::Unknown;
    };
    let status = if file.read_in_part().contains(&fact.relation) {
        FactSlotStatus::Unknown
    } else {
        match file.rows_known(fact.relation) {
            RowsKnown::Rows => FactSlotStatus::Occupied,
            RowsKnown::NoRows => FactSlotStatus::Empty,
            RowsKnown::Unknown => match file.facts(fact.relation) {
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

/// Builds or reuses the per-file lazy value-to-position index for `(slot, column)` in place.
fn fact_filtered_nodes<F>(
    program: &WitnessProgram,
    slot: FactSlot,
    filter: &FactColumnFilter,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let Some(fact) = program.as_ref().facts.get(slot.0) else {
        return DomainMemoAnswer::Unconstrained;
    };
    let Some(key_col) = fact.key_column else {
        return DomainMemoAnswer::Unconstrained;
    };
    if file.read_in_part().contains(&fact.relation) {
        return DomainMemoAnswer::Unconstrained;
    }
    let cache_key = FactColumnKey {
        slot,
        column: filter.column,
    };
    let index = match eval.fact_index.columns.entry(cache_key) {
        Entry::Occupied(occupied) => occupied.into_mut(),
        Entry::Vacant(vacant) => {
            let Facts::Rows(reader) = file.facts(fact.relation) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let key_cursor = reader.column(key_col);
            let val_cursor = reader.column(filter.column);
            let mut built: FxHashMap<IndexedWord, Vec<Position>> = FxHashMap::default();
            for row_idx in 0_usize..usize::from(reader.rows()) {
                if let Some(row) = row_number(Count::from(row_idx))
                    && let Ok(pos_u32) = u32::try_from(u64::from(key_cursor.at(row)))
                {
                    let key = IndexedWord(u64::from(val_cursor.at(row)));
                    built.entry(key).or_default().push(Position::from(pos_u32));
                }
            }
            vacant.insert(built)
        }
    };
    let mut mask = WitnessBitMask::default();
    for &lit in &filter.literals {
        if let Some(positions) = index.get(&IndexedWord(u64::from(u32::from(lit)))) {
            for &pos in positions {
                mask.insert_position(pos);
            }
        }
    }
    DomainMemoAnswer::Nodes(mask)
}

/// Evaluates a `ScreenDomain::Fact` or `ScreenDomain::FactMatching` over a lent reader.
#[must_use = "Use the evaluated fact domain to compute node witnesses."]
pub(crate) fn eval_fact_domain<F>(
    program: &WitnessProgram,
    domain: &ScreenDomain,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    match domain {
        ScreenDomain::Fact {
            slot,
            filter: Some(col_filter),
        } => fact_filtered_nodes(program, *slot, col_filter, file, eval),
        ScreenDomain::Fact { slot, filter: None } => {
            let Some(fact) = program.as_ref().facts.get(slot.0) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let Some(key_col) = fact.key_column else {
                return DomainMemoAnswer::Unconstrained;
            };
            if file.read_in_part().contains(&fact.relation) {
                return DomainMemoAnswer::Unconstrained;
            }
            let Facts::Rows(reader) = file.facts(fact.relation) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let cursor = reader.column(key_col);
            let mut mask = WitnessBitMask::default();
            for row_idx in 0_usize..usize::from(reader.rows()) {
                if let Some(row) = row_number(Count::from(row_idx))
                    && let Ok(pos_u32) = u32::try_from(u64::from(cursor.at(row)))
                {
                    mask.insert_position(Position::from(pos_u32));
                }
            }
            DomainMemoAnswer::Nodes(mask)
        }
        ScreenDomain::FactMatching {
            slot,
            column,
            pattern,
            polarity,
        } => {
            let Some(fact) = program.as_ref().facts.get(slot.0) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let Some(key_col) = fact.key_column else {
                return DomainMemoAnswer::Unconstrained;
            };
            if file.read_in_part().contains(&fact.relation) {
                return DomainMemoAnswer::Unconstrained;
            }
            let Facts::Rows(reader) = file.facts(fact.relation) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let (key_cur, val_cur) = (reader.column(key_col), reader.column(*column));
            let mut mask = WitnessBitMask::default();
            for row_idx in 0_usize..usize::from(reader.rows()) {
                if let Some(row) = row_number(Count::from(row_idx))
                    && let Ok(word_u32) = u32::try_from(u64::from(val_cur.at(row)))
                    && match_word_cached(
                        program,
                        *pattern,
                        TextId::from(word_u32),
                        *polarity,
                        file,
                        eval,
                    ) == BitHit::Present
                    && let Ok(pos_u32) = u32::try_from(u64::from(key_cur.at(row)))
                {
                    mask.insert_position(Position::from(pos_u32));
                }
            }
            DomainMemoAnswer::Nodes(mask)
        }
        ScreenDomain::Any
        | ScreenDomain::Empty
        | ScreenDomain::HasParent
        | ScreenDomain::Kind(_)
        | ScreenDomain::Text(_)
        | ScreenDomain::TextMatching { .. }
        | ScreenDomain::Both { .. }
        | ScreenDomain::Either { .. }
        | ScreenDomain::Parents(_)
        | ScreenDomain::Children(_) => DomainMemoAnswer::Unconstrained,
    }
}

/// Evaluates `ScreenNeed::FactColumnMatches` via `any_word` first, falling back to `facts`.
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
    let Some(fact) = program.as_ref().facts.get(slot.0) else {
        return NeedMemoAnswer::MayHold;
    };
    if file.read_in_part().contains(&fact.relation) {
        return NeedMemoAnswer::MayHold;
    }
    let scan = file.any_word(fact.relation, column, |cell| {
        let hit = match cell {
            ScreenWord::Known(word_id) => {
                match_word_cached(program, pattern, word_id, polarity, file, eval)
            }
            ScreenWord::Text(raw) => match_bytes_direct(program, pattern, raw, polarity),
        };
        match hit {
            BitHit::Present => WordMatch::Matches,
            BitHit::Absent => WordMatch::Misses,
        }
    });
    match scan {
        WordScan::NoneMatched => NeedMemoAnswer::Empty,
        WordScan::Matched => NeedMemoAnswer::MayHold,
        WordScan::Unknown => match file.facts(fact.relation) {
            Facts::Unknown => NeedMemoAnswer::MayHold,
            Facts::Rows(reader) => {
                let cursor = reader.column(column);
                for row_idx in 0_usize..usize::from(reader.rows()) {
                    if let Some(row) = row_number(Count::from(row_idx))
                        && let Ok(word_u32) = u32::try_from(u64::from(cursor.at(row)))
                        && match_word_cached(
                            program,
                            pattern,
                            TextId::from(word_u32),
                            polarity,
                            file,
                            eval,
                        ) == BitHit::Present
                    {
                        return NeedMemoAnswer::MayHold;
                    }
                }
                NeedMemoAnswer::Empty
            }
        },
    }
}

/// Iterates every set [`Position`] in `mask` and invokes `visit`.
pub(crate) fn for_each_position(mask: &WitnessBitMask, mut visit: impl FnMut(Position)) {
    for (word_idx, word) in mask.words.iter().enumerate() {
        let mut bits = word.0;
        let base = word_idx.saturating_mul(BITS_PER_WORD);
        while bits != 0_u64 {
            let tz = usize::try_from(bits.trailing_zeros()).unwrap_or(0_usize);
            bits &= bits.wrapping_sub(1_u64);
            if let Ok(pos) = u32::try_from(base.saturating_add(tz)) {
                visit(Position::from(pos));
            }
        }
    }
}
