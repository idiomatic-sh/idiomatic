//! Fact existence probes, lazy column value-to-position indexing, and cached pattern tests.

use super::interface::ProbeServicePort;
use super::types::{GuardContext, GuardDecision};
use crate::screen::concepts::compile::types::{
    FactColumnFilter, FactScalarTest, FactSlot, FlagTarget, PatternSlot, Polarity, ScreenDomain,
    WitnessProgram,
};
use crate::screen::concepts::distinct_words::interface::DistinctWords as _;
use crate::screen::concepts::patterns::service::test_pattern;
use crate::screen::concepts::patterns::types::{CompiledOutcome, CompiledPattern, PatternMatch};
use crate::screen::concepts::position_set::interface::PositionSet as _;
use crate::screen::concepts::tag_probe::interface::TagProbe as _;
use crate::screen::concepts::witness_run::constants::{
    BITS_PER_WORD, LITERAL_LIST_END, MAX_FACT_BITMASK_KEY,
};
use crate::screen::concepts::witness_run::types::{
    DomainMemoAnswer, FactColumnIndex, FactColumnKey, FactSlotStatus, IndexedWord, NeedMemoAnswer,
    PosLink, PreparedTagProbe, SlotVerdict, TagSlotTable, WitnessBitMask, WitnessEvalState,
};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown, ScreenCount, ScreenPoint,
    ScreenScratch, Screens, Verdict, WordMatch,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_operators::Comparator;
use ryo_plan::lower::types::BindingNumber;
use ryo_symbols::lookup::types::TextId;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, Count, DirectSlice, Position, RowCount, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
};
use ryo_tree::tree_read::types::Presence;
use std::collections::hash_map::Entry;

/// Scans up to `row_count` cells of `cursor`, invoking `visit` until it returns `ControlFlow::Break`.
pub(crate) fn scan_column_cells<C, B>(
    cursor: C,
    row_count: RowCount,
    mut visit: impl FnMut(CellWord) -> core::ops::ControlFlow<B>,
) -> core::ops::ControlFlow<B>
where
    C: ryo_table::column_read::interface::ColumnReadServicePort,
{
    let total = usize::from(row_count);
    match cursor.direct_slice() {
        DirectSlice::Contiguous(words) => {
            for &cell in words.iter().take(total) {
                visit(cell)?;
            }
        }
        DirectSlice::Translated => {
            for row_idx in 0_usize..total {
                let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                visit(cursor.at(row))?;
            }
        }
    }
    core::ops::ControlFlow::Continue(())
}

/// Converts a row index `Count` into `RowNumber` when representable.
fn row_number(idx: Count) -> Option<RowNumber> {
    let Ok(val) = u32::try_from(usize::from(idx)) else {
        return None;
    };
    Some(RowNumber::from(val))
}

/// Last tested `(word, hit)` cached in a register across tight word loops.
#[derive(Clone, Copy)]
pub(crate) struct LastWordHit {
    /// Word identifier tested on the previous iteration.
    pub word: TextId,
    /// Match result for `word`.
    pub hit: PatternMatch,
}

/// Pre-fetched compiled pattern handle for tight word-matching loops.
#[derive(Clone, Copy)]
pub(crate) struct CompiledWordMatcher<'a> {
    /// Precomputed cache probe state for `(scope_tag, pattern_slot)`.
    pub prepared: PreparedTagProbe,
    /// Required match polarity.
    pub polarity: Polarity,
    /// Borrowed compiled pattern.
    pub pattern: &'a CompiledPattern,
}

/// Evaluates a pre-fetched compiled `matcher` against one worker `TextId` using `tag_cache`.
#[must_use = "Inspect PatternMatch to decide whether the word matched, missed, or is unknown."]
pub(crate) fn match_compiled_word_in_cache<F>(
    matcher: CompiledWordMatcher<'_>,
    word: TextId,
    file: &F,
    tag_cache: &mut TagSlotTable,
) -> PatternMatch
where
    F: ScreenFile,
{
    let Some(verdict) = tag_cache.probe_prepared(matcher.prepared, word, || {
        let mut result = None;
        let _matched: WordMatch =
            file.test_text(word, |bytes| match test_pattern(matcher.pattern, bytes) {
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
    }) else {
        return PatternMatch::Unknown;
    };
    match (verdict, matcher.polarity) {
        (SlotVerdict::Matches, Polarity::Positive) => PatternMatch::Matches,
        (SlotVerdict::Misses, Polarity::Positive) => PatternMatch::Misses,
    }
}

/// Evaluates `pattern` against one worker `TextId` using the 4096-slot tagged cache.
#[cfg(test)]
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
    let Some(pattern) = program.patterns.get(pattern_slot.0) else {
        return PatternMatch::Unknown;
    };
    if matches!(pattern.outcome, CompiledOutcome::Refused) {
        return PatternMatch::Unknown;
    }
    let prepared = eval
        .tag_cache
        .prepare(program.scope_tag, Count::from(pattern_slot.0));
    match_compiled_word_in_cache(
        CompiledWordMatcher {
            prepared,
            polarity,
            pattern,
        },
        word,
        file,
        &mut eval.tag_cache,
    )
}

/// Result of checking a relation via `rows_known` and lending its reader when non-empty.
pub(crate) enum CachedFactReader<R> {
    /// Relation has zero rows.
    Empty,
    /// Relation is non-empty; lent reader attached.
    Rows(R),
    /// Relation is unavailable or unreadable; caller must treat conservatively.
    Unknown,
}

/// Inspects `relation` via `rows_known` first and lends `facts`, filling on first demand when needed.
pub(crate) fn fact_reader<F>(
    file: &F,
    relation: ryo_relations::catalog::types::Relation,
) -> CachedFactReader<F::Reader<'_>>
where
    F: ScreenFile,
{
    match file.rows_known(relation) {
        RowsKnown::NoRows => CachedFactReader::Empty,
        RowsKnown::Rows | RowsKnown::Unknown => match file.facts(relation) {
            Facts::Rows(reader) if usize::from(reader.rows()) == 0_usize => CachedFactReader::Empty,
            Facts::Rows(reader) => CachedFactReader::Rows(reader),
            Facts::Unknown => CachedFactReader::Unknown,
        },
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
    relation: ryo_relations::catalog::types::Relation,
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
    let end = PosLink(LITERAL_LIST_END);
    let index = match eval.fact_index.columns.entry(cache_key) {
        Entry::Occupied(occupied) => occupied.into_mut(),
        Entry::Vacant(vacant) => {
            let reader = match fact_reader(file, relation) {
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
                let idx_u32 = u32::try_from(col_idx.positions.len()).unwrap_or(LITERAL_LIST_END);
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
            mask.insert_position(pos);
            cursor = index.previous.get(idx).copied().unwrap_or(end);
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
    let Some(compiled_pat) = program.patterns.get(pattern.0) else {
        return DomainMemoAnswer::Unconstrained;
    };
    if matches!(compiled_pat.outcome, CompiledOutcome::Refused) {
        return DomainMemoAnswer::Unconstrained;
    }
    let reader = match fact_reader(file, relation) {
        CachedFactReader::Empty => return DomainMemoAnswer::exact(WitnessBitMask::default()),
        CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
        CachedFactReader::Rows(reader) => reader,
    };
    let matcher = CompiledWordMatcher {
        prepared: eval
            .tag_cache
            .prepare(program.scope_tag, Count::from(pattern.0)),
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
                    match_compiled_word_in_cache(matcher, word, file, &mut eval.tag_cache);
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
    let reader = match fact_reader(file, relation) {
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
    let reader = match fact_reader(file, fact.relation) {
        CachedFactReader::Empty => return NeedMemoAnswer::Empty,
        CachedFactReader::Unknown => return NeedMemoAnswer::MayHold,
        CachedFactReader::Rows(reader) => reader,
    };
    if scalar_kind_matches(reader.kind(column), test) == Presence::Absent {
        return NeedMemoAnswer::MayHold;
    }
    let found = scan_column_cells(reader.column(column), reader.rows(), |cell| {
        if fact_scalar_holds(cell, test) == Presence::Present {
            core::ops::ControlFlow::Break(())
        } else {
            core::ops::ControlFlow::Continue(())
        }
    });
    if found.is_break() {
        NeedMemoAnswer::MayHold
    } else {
        NeedMemoAnswer::Empty
    }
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
            let reader = match fact_reader(file, relation) {
                CachedFactReader::Empty => {
                    return DomainMemoAnswer::exact(WitnessBitMask::default());
                }
                CachedFactReader::Unknown => return DomainMemoAnswer::Unconstrained,
                CachedFactReader::Rows(reader) => reader,
            };
            let mut mask = WitnessBitMask::default();
            let outcome = scan_column_cells(reader.column(key_col), reader.rows(), |cell| {
                let Ok(pos_u32) = u32::try_from(u64::from(cell)) else {
                    return core::ops::ControlFlow::Break(());
                };
                if pos_u32 >= MAX_FACT_BITMASK_KEY {
                    return core::ops::ControlFlow::Break(());
                }
                mask.insert_position(Position::from(pos_u32));
                core::ops::ControlFlow::Continue(())
            });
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

/// Evaluates `ScreenNeed::SyntaxMatches` using the lazy distinct-word scanner and tagged cache.
#[must_use = "Inspect NeedMemoAnswer to decide whether any syntax word matches."]
pub(crate) fn eval_syntax_matches<F>(
    program: &WitnessProgram,
    pattern_slot: PatternSlot,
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
    let Some(pattern) = program.patterns.get(pattern_slot.0) else {
        return NeedMemoAnswer::MayHold;
    };
    if matches!(pattern.outcome, CompiledOutcome::Refused) {
        return NeedMemoAnswer::MayHold;
    }
    let matcher = CompiledWordMatcher {
        prepared: eval
            .tag_cache
            .prepare(program.scope_tag, Count::from(pattern_slot.0)),
        polarity,
        pattern,
    };
    let tag_cache = &mut eval.tag_cache;
    let distinct = &mut eval.distinct_words;
    for &word in &distinct.unique {
        if match_compiled_word_in_cache(matcher, word, file, tag_cache) != PatternMatch::Misses {
            return NeedMemoAnswer::MayHold;
        }
    }
    while let Some(word) = distinct.next_distinct(words) {
        if match_compiled_word_in_cache(matcher, word, file, tag_cache) != PatternMatch::Misses {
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
    let partials = guard_ctx.partials;
    let recovered = guard_ctx.parse == ParseRecovery::Recovered;
    let clause_plan = screens.clauses.by_binding.get(&binding);
    let witness_plan = screens.program.by_binding.get(&binding);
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
    GuardDecision::Evaluate
}

/// Resolve deferred exclusions and check partial or recovered input before exact screening.
#[derive(Clone, Debug)]
pub(super) struct ProbeService<I> {
    /// Measuring adapter shared with the witness pass.
    instruments: I,
}
impl<I> ProbeService<I>
where
    I: Instruments,
{
    /// Bind the recorder once when constructing the witness pass.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> ProbeServicePort for ProbeService<I> {
    /// Queue unresolved bindings and return the number already known to require evaluation.
    fn resolve<F>(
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
        let mut survivors = 0_usize;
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

        Count::from(survivors)
    }
}
