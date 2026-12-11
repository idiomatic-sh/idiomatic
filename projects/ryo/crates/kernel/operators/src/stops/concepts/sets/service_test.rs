//! Unit tests for `SymbolSet` bitmask lookup and physical column projection mapping.

use super::service::{physical_column, symbol_set_contains};
use crate::compare::types::{BitMask, BlockIndex, LiteralWord, SymbolSet, WordBlock};
use ryo_table::{CellWord, ColumnNumber};
use ryo_tree::Presence;

#[test]
fn symbol_set_contains_handles_linear_and_binary_search_paths() {
    let words: Vec<LiteralWord> = [1_u64, 65, 130, 260, 520, 1024]
        .into_iter()
        .map(LiteralWord)
        .collect();
    let blocks: Vec<WordBlock> = words
        .iter()
        .map(|word| WordBlock {
            block: BlockIndex(word.0 / 64_u64),
            bits: BitMask(1_u64 << (word.0 % 64_u64)),
        })
        .collect();
    let set = SymbolSet {
        words: words.into(),
        blocks: blocks.into(),
    };
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(1_u64)),
        Presence::Present
    );
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(1024_u64)),
        Presence::Present
    );
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(2_u64)),
        Presence::Absent
    );
    assert_eq!(
        symbol_set_contains(&set, CellWord::from(9999_u64)),
        Presence::Absent
    );
}

#[test]
fn physical_column_maps_projected_and_identity_columns() {
    assert_eq!(
        physical_column(&[], ColumnNumber::from(3_u32)),
        Some(ColumnNumber::from(3_u32))
    );
    let projected = [ColumnNumber::from(1_u32), ColumnNumber::from(3_u32)];
    assert_eq!(
        physical_column(&projected, ColumnNumber::from(1_u32)),
        Some(ColumnNumber::from(3_u32))
    );
    assert_eq!(physical_column(&projected, ColumnNumber::from(2_u32)), None);
}
