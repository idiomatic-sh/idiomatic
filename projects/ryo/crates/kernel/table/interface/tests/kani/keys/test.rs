use instrumentation::Off;
use ryo_table::row_key::interface::RowKeyServicePort as _;
use ryo_table::row_key::types::InlineKey;
use ryo_table::row_lookup::interface::RowLookupServicePort as _;
use ryo_table::row_lookup::types::{IndexKey, IndexSpare};
use ryo_table::table::types::{CellWord, RowBuffer, RowNumber};
use ryo_table::{row_key, row_lookup};
use std::borrow::Borrow as _;

fn check_key(prefix: [u64; 4], last: u64, other: u64) {
    let cells = prefix.map(CellWord::from);
    let inline = InlineKey::from(cells.as_slice());
    let borrowed: &[CellWord] = inline.borrow();
    assert_eq!(borrowed, cells);

    let [first, second, third, fourth] = cells;
    let wide = [first, second, third, fourth, CellWord::from(last)];
    let key = InlineKey::from(wide.as_slice());
    let wide_cells: &[CellWord] = key.borrow();
    assert_eq!(wide_cells, wide);
    assert_ne!(key, inline);
    let alternative = [first, second, third, fourth, CellWord::from(other)];
    assert_eq!(
        key == InlineKey::from(alternative.as_slice()),
        last == other
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn keys_preserve_length_and_cells_across_the_inline_limit() {
    check_key(kani::any(), kani::any(), kani::any());
}

#[test]
fn a_fifth_word_counts_even_when_zero() {
    check_key([0; 4], 0, 0);
    check_key([1, 2, 3, u64::MAX], 0, u64::MAX);
}

fn check_first_rows(first: u64, second: u64) {
    let service = row_key::factory::new(Off);
    let column = [first, second, first].map(CellWord::from);
    let mut order = RowBuffer::default();
    let mut kept = RowBuffer::default();
    let count = service.first_rows(
        std::iter::once(column.into_iter()),
        column.len().into(),
        &mut order,
        &mut kept,
    );
    assert_eq!(usize::from(count), kept.as_ref().len());
    if first == second {
        assert_eq!(kept.as_ref(), [RowNumber::from(0)]);
    } else {
        assert_eq!(kept.as_ref(), [0, 1].map(RowNumber::from));
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn grouping_keeps_first_occurrences_in_source_order() {
    check_first_rows(kani::any(), kani::any());
}

#[test]
fn grouping_equal_and_reverse_sorted_keys() {
    check_first_rows(0, 0);
    check_first_rows(u64::MAX, 0);
    check_first_rows(0, u64::MAX);
}

fn check_postings(word: u64) {
    let mut lookup = row_lookup::factory::new(Off, IndexSpare::default());
    let key = lookup.key_of(std::iter::once(CellWord::from(word)));
    assert_eq!(u64::from(key), word);
    let null = IndexKey::from(u64::MAX);
    let index = lookup.build([key, null, key].into_iter());
    let rows = lookup.get(&index, key);
    if word == u64::MAX {
        assert_eq!(rows.0, [0, 1, 2].map(RowNumber::from));
    } else {
        assert_eq!(rows.0, [0, 2].map(RowNumber::from));
        assert_eq!(lookup.get(&index, null).0, [RowNumber::from(1)]);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn lookup_returns_all_matching_rows_including_nulls_in_order() {
    check_postings(kani::any());
}

#[test]
fn postings_near_the_null_key() {
    for word in [0, u64::from(u32::MAX), u64::MAX - 1, u64::MAX] {
        check_postings(word);
    }
}
