//! Fact existence probes, lazy column value-to-position indexing, and cached pattern tests.

use crate::screen::concepts::compile::types::{
    FactColumnFilter, FactScalarTest, FactSlot, FlagTarget, PatternSlot, Polarity, ScreenDomain,
    WitnessProgram,
};
use crate::screen::concepts::evaluate::constants::{BITS_PER_WORD, MAX_FACT_BITMASK_KEY};
use crate::screen::concepts::evaluate::types::{
    DomainMemoAnswer, FactColumnKey, FactSlotStatus, IndexedWord, NeedMemoAnswer, SlotVerdict,
    WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::patterns::service::{match_bytes_direct, test_pattern};
use crate::screen::concepts::patterns::types::{CompiledOutcome, PatternMatch};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Facts, PositionWords, ProjectionCoverage, RowsKnown, ScreenWord, WordMatch, WordScan,
};
use rustc_hash::FxHashMap;
use ryo_operators::Comparator;
use ryo_symbols::TextId;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Count, Position, RowNumber, StoredRead as _,
    TableColumns as _,
};
use ryo_tree::Presence;
use std::collections::hash_map::Entry;

/// Converts a row index `Count` into `RowNumber` when representable.
fn row_number(idx: Count) -> Option<RowNumber> {
    let Ok(val) = u32::try_from(usize::from(idx)) else {
        return None;
    };
    Some(RowNumber::from(val))
}

/// Evaluates `pattern` against one worker `TextId` using the 4096-slot tagged cache.
#[must_use = "Inspect PatternMatch to decide whether the word matched, missed, or is unknown."]
pub(crate) fn match_word_cached<F>(
    program: &WitnessProgram,
    pattern_slot: PatternSlot,
    word: TextId,
    polarity: Polarity,
    file: &F,
    eval: &mut WitnessEvalState,
) -> PatternMatch
where
    F: ScreenFile,
{
    let state = program;
    let Some(pattern) = state.patterns.get(pattern_slot.0) else {
        return PatternMatch::Unknown;
    };
    if matches!(pattern.outcome, CompiledOutcome::Refused) {
        return PatternMatch::Unknown;
    }
    let Some(verdict) =
        eval.tag_cache
            .probe(state.scope_tag, Count::from(pattern_slot.0), word, || {
                let mut result = None;
                let _matched: WordMatch =
                    file.test_text(word, |bytes| match test_pattern(pattern, bytes) {
                        PatternMatch::Matches => {
                            result = Some(SlotVerdict::Matches);
                            WordMatch::Matches
                        }
                        PatternMatch::Misses => {
                            result = Some(SlotVerdict::Misses);
                            WordMatch::Misses
                        }
                        PatternMatch::Unknown => {
                            result = None;
                            WordMatch::Misses
                        }
                    });
                result
            })
    else {
        return PatternMatch::Unknown;
    };
    match (verdict, polarity) {
        (SlotVerdict::Matches, Polarity::Positive) => PatternMatch::Matches,
        (SlotVerdict::Misses, Polarity::Positive) => PatternMatch::Misses,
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
    let Some(fact) = program.facts.get(slot.0) else {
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

/// Resolved complete fact relation and its key column ordinal.
struct FactKeyColumn {
    /// Catalog relation backing the fact slot.
    relation: ryo_relations::Relation,
    /// Key column ordinal carrying tree node positions.
    key_col: ColumnNumber,
}

/// Resolves `(relation, key_column)` for a complete fact slot, returning `None` if unreadable/partial.
fn fact_relation_key<F>(program: &WitnessProgram, slot: FactSlot, file: &F) -> Option<FactKeyColumn>
where
    F: ScreenFile,
{
    let fact = program.facts.get(slot.0)?;
    let key_col = fact.key_column?;
    if file.read_in_part().contains(&fact.relation) {
        return None;
    }
    Some(FactKeyColumn {
        relation: fact.relation,
        key_col,
    })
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
    let Some(FactKeyColumn { relation, key_col }) = fact_relation_key(program, slot, file) else {
        return DomainMemoAnswer::Unconstrained;
    };
    let cache_key = FactColumnKey {
        slot,
        column: filter.column,
    };
    let index = match eval.fact_index.columns.entry(cache_key) {
        Entry::Occupied(occupied) => occupied.into_mut(),
        Entry::Vacant(vacant) => {
            let Facts::Rows(reader) = file.facts(relation) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let key_cursor = reader.column(key_col);
            let val_cursor = reader.column(filter.column);
            let mut built: FxHashMap<IndexedWord, Vec<Position>> = FxHashMap::default();
            for row_idx in 0_usize..usize::from(reader.rows()) {
                if let Some(row) = row_number(Count::from(row_idx)) {
                    let raw_key = u64::from(key_cursor.at(row));
                    let stored = match u32::try_from(raw_key) {
                        Ok(pos_u32) if pos_u32 < MAX_FACT_BITMASK_KEY => Position::from(pos_u32),
                        Ok(_) | Err(_) => Position::from(MAX_FACT_BITMASK_KEY),
                    };
                    let key = IndexedWord(u64::from(val_cursor.at(row)));
                    built.entry(key).or_default().push(stored);
                }
            }
            vacant.insert(built)
        }
    };
    let mut mask = WitnessBitMask::default();
    for &lit in &filter.literals {
        if let Some(positions) = index.get(&IndexedWord(u64::from(u32::from(lit)))) {
            for &pos in positions {
                if u32::from(pos) >= MAX_FACT_BITMASK_KEY {
                    return DomainMemoAnswer::Unconstrained;
                }
                mask.insert_position(pos);
            }
        }
    }
    DomainMemoAnswer::exact(mask)
}

/// Evaluates `ScreenDomain::FactMatching` over a lent reader with huge-key and unknown-pattern guards.
fn fact_matching_nodes<F>(
    program: &WitnessProgram,
    slot: FactSlot,
    column: ColumnNumber,
    pattern: PatternSlot,
    polarity: Polarity,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let Some(FactKeyColumn { relation, key_col }) = fact_relation_key(program, slot, file) else {
        return DomainMemoAnswer::Unconstrained;
    };
    if program
        .patterns
        .get(pattern.0)
        .is_none_or(|pat| matches!(pat.outcome, CompiledOutcome::Refused))
    {
        return DomainMemoAnswer::Unconstrained;
    }
    let Facts::Rows(reader) = file.facts(relation) else {
        return DomainMemoAnswer::Unconstrained;
    };
    let (key_cur, val_cur) = (reader.column(key_col), reader.column(column));
    let mut mask = WitnessBitMask::default();
    for row_idx in 0_usize..usize::from(reader.rows()) {
        let Some(row) = row_number(Count::from(row_idx)) else {
            return DomainMemoAnswer::Unconstrained;
        };
        let Ok(word_u32) = u32::try_from(u64::from(val_cur.at(row))) else {
            return DomainMemoAnswer::Unconstrained;
        };
        match match_word_cached(
            program,
            pattern,
            TextId::from(word_u32),
            polarity,
            file,
            eval,
        ) {
            PatternMatch::Unknown => return DomainMemoAnswer::Unconstrained,
            PatternMatch::Misses => {}
            PatternMatch::Matches => {
                let Ok(pos_u32) = u32::try_from(u64::from(key_cur.at(row))) else {
                    return DomainMemoAnswer::Unconstrained;
                };
                if pos_u32 >= MAX_FACT_BITMASK_KEY {
                    return DomainMemoAnswer::Unconstrained;
                }
                mask.insert_position(Position::from(pos_u32));
            }
        }
    }
    DomainMemoAnswer::exact(mask)
}

/// Evaluates a raw numeric or boolean flag cell against `test`, rejecting `u64::MAX` NULLs.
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

/// Reports whether `kind` matches the cell kind expected by `test`.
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

/// Evaluates `ScreenDomain::FactScalar` over a lent reader with kind and huge-key guards.
fn fact_scalar_nodes<F>(
    program: &WitnessProgram,
    slot: FactSlot,
    column: ColumnNumber,
    test: FactScalarTest,
    file: &F,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let Some(FactKeyColumn { relation, key_col }) = fact_relation_key(program, slot, file) else {
        return DomainMemoAnswer::Unconstrained;
    };
    let Facts::Rows(reader) = file.facts(relation) else {
        return DomainMemoAnswer::Unconstrained;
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
            mask.insert_position(Position::from(pos_u32));
        }
    }
    DomainMemoAnswer::exact(mask)
}

/// Evaluates `ScreenNeed::FactColumnScalar` directly against a lent reader's numeric or flag column.
#[must_use = "Inspect NeedMemoAnswer to decide whether any fact column cell satisfies the scalar test."]
pub(crate) fn eval_fact_column_scalar<F>(
    program: &WitnessProgram,
    slot: FactSlot,
    column: ColumnNumber,
    test: FactScalarTest,
    file: &F,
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
    let Facts::Rows(reader) = file.facts(fact.relation) else {
        return NeedMemoAnswer::MayHold;
    };
    if scalar_kind_matches(reader.kind(column), test) == Presence::Absent {
        return NeedMemoAnswer::MayHold;
    }
    let cursor = reader.column(column);
    for row_idx in 0_usize..usize::from(reader.rows()) {
        let Some(row) = row_number(Count::from(row_idx)) else {
            return NeedMemoAnswer::MayHold;
        };
        if fact_scalar_holds(cursor.at(row), test) == Presence::Present {
            return NeedMemoAnswer::MayHold;
        }
    }
    NeedMemoAnswer::Empty
}

/// Evaluates a `ScreenDomain::Fact`, `FactMatching`, or `FactScalar` over a lent reader.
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
            let Some(FactKeyColumn { relation, key_col }) = fact_relation_key(program, *slot, file)
            else {
                return DomainMemoAnswer::Unconstrained;
            };
            let Facts::Rows(reader) = file.facts(relation) else {
                return DomainMemoAnswer::Unconstrained;
            };
            let cursor = reader.column(key_col);
            let mut mask = WitnessBitMask::default();
            for row_idx in 0_usize..usize::from(reader.rows()) {
                let Some(row) = row_number(Count::from(row_idx)) else {
                    return DomainMemoAnswer::Unconstrained;
                };
                let Ok(pos_u32) = u32::try_from(u64::from(cursor.at(row))) else {
                    return DomainMemoAnswer::Unconstrained;
                };
                if pos_u32 >= MAX_FACT_BITMASK_KEY {
                    return DomainMemoAnswer::Unconstrained;
                }
                mask.insert_position(Position::from(pos_u32));
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::FactMatching {
            slot,
            column,
            pattern,
            polarity,
        } => fact_matching_nodes(program, *slot, *column, *pattern, *polarity, file, eval),
        ScreenDomain::FactScalar { slot, column, test } => {
            fact_scalar_nodes(program, *slot, *column, *test, file)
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
    let Some(fact) = program.facts.get(slot.0) else {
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
            PatternMatch::Matches | PatternMatch::Unknown => WordMatch::Matches,
            PatternMatch::Misses => WordMatch::Misses,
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
                    let Some(row) = row_number(Count::from(row_idx)) else {
                        return NeedMemoAnswer::MayHold;
                    };
                    let Ok(word_u32) = u32::try_from(u64::from(cursor.at(row))) else {
                        return NeedMemoAnswer::MayHold;
                    };
                    if matches!(
                        match_word_cached(
                            program,
                            pattern,
                            TextId::from(word_u32),
                            polarity,
                            file,
                            eval,
                        ),
                        PatternMatch::Matches | PatternMatch::Unknown
                    ) {
                        return NeedMemoAnswer::MayHold;
                    }
                }
                NeedMemoAnswer::Empty
            }
        },
    }
}

/// Evaluates `ScreenDomain::TextMatching` over projected words under complete coverage.
#[must_use = "Inspect DomainMemoAnswer for text pattern matching positions."]
pub(crate) fn eval_text_matching_domain<F>(
    program: &WitnessProgram,
    pattern: PatternSlot,
    polarity: Polarity,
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
    let mut mask = WitnessBitMask::default();
    for (idx, &word) in words.iter().enumerate() {
        match match_word_cached(program, pattern, word, polarity, file, eval) {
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

/// Evaluates `ScreenNeed::SyntaxMatches` using the lazy distinct-word scanner and tagged cache.
#[must_use = "Inspect NeedMemoAnswer to decide whether any syntax word matches."]
pub(crate) fn eval_syntax_matches<F>(
    program: &WitnessProgram,
    pattern: PatternSlot,
    polarity: Polarity,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    if file.complete().words != ProjectionCoverage::Complete {
        return NeedMemoAnswer::MayHold;
    }
    let PositionWords::Projected(words) = file.words() else {
        return NeedMemoAnswer::MayHold;
    };
    let existing_len = eval.distinct_words.unique.len();
    for idx in 0_usize..existing_len {
        let Some(&word) = eval.distinct_words.unique.get(idx) else {
            break;
        };
        if match_word_cached(program, pattern, word, polarity, file, eval) != PatternMatch::Misses {
            return NeedMemoAnswer::MayHold;
        }
    }
    while let Some(word) = eval.distinct_words.next_distinct(words) {
        if match_word_cached(program, pattern, word, polarity, file, eval) != PatternMatch::Misses {
            return NeedMemoAnswer::MayHold;
        }
    }
    NeedMemoAnswer::Empty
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
