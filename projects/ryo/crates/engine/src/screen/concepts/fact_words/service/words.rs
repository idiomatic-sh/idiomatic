//! Scalar predicate evaluation and bitset word deduplication helpers for fact word scanning.
use super::super::types::SeenMark;
use crate::screen::concepts::compile::types::{FactScalarTest, FlagTarget};
use crate::screen::concepts::witness_run::constants::{BITS_PER_WORD, MAX_FACT_WORD_BITSET_ID};
use crate::screen::concepts::witness_run::types::BitWord;
use ryo_operators::compare::types::Comparator;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};
use ryo_tree::tree_read::types::Presence;

/// Convert an offset to a representable table row.
pub(super) fn row_number(idx: Count) -> Option<RowNumber> {
    match u32::try_from(usize::from(idx)) {
        Ok(raw) => Some(RowNumber::from(raw)),
        Err(_) => None,
    }
}

/// Compare a decoded scalar.
pub(super) fn fact_scalar_holds(cell: CellWord, test: FactScalarTest) -> Presence {
    let raw = u64::from(cell);
    if raw == u64::MAX {
        return Presence::Absent;
    }
    let matched = match test {
        FactScalarTest::Number { comparator, value } => {
            let (lhs, rhs) = (raw.cast_signed(), i64::from(value));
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
pub(super) const fn scalar_kind_matches(kind: CellKind, test: FactScalarTest) -> Presence {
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
pub(super) fn mark_seen_word(
    seen: &mut Vec<BitWord>,
    unique: &mut Vec<TextId>,
    word: TextId,
) -> SeenMark {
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
pub(super) fn clear_seen_words(seen: &mut [BitWord], unique: &[TextId]) {
    for &word in unique {
        let Ok(raw) = usize::try_from(u32::from(word)) else {
            continue;
        };
        if let Some(slot) = seen.get_mut(raw / BITS_PER_WORD) {
            slot.0 = 0_u64;
        }
    }
}
