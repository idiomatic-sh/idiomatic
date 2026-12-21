//! Table contracts for `cargo kani --tests -p idiomatic-sh-ryo-table`.
//! Ordinary tests exercise the same assertions on boundary values.
#![cfg(test)]

use instrumentation::Off;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{CellWord, Half, WordRenumbering};
use ryo_table::{factory, row_key, row_lookup};

mod keys;

fn check_half(raw: u32) {
    let half = Half::from(raw);
    assert_eq!(u32::from(half), raw, "half word");
    assert_eq!(
        usize::from(half),
        usize::try_from(raw).expect("half fits usize")
    );
}

#[cfg(kani)]
#[kani::proof]
fn half_widens_losslessly() {
    check_half(kani::any());
}

#[test]
fn half_boundaries() {
    for raw in [0, 1, 65_535, 65_536, u32::MAX] {
        check_half(raw);
    }
}

fn table() -> impl TableServicePort {
    factory::new(
        Off,
        row_key::factory::new(Off),
        row_lookup::factory::new(Off, IndexSpare::default()),
    )
}

fn check_own(base: u32, reserved: u32, own: u32) {
    let service = table();
    let next = CellWord::from(1);
    let mut special = service.reserved_words(0.into());
    service.reserve(&mut special, next, u64::from(reserved).into());
    let mut map = service.word_map(WordRenumbering(&[Half::from(base)]), special);
    assert_eq!(u32::from(map[next]), reserved);

    let run = CellWord::from(u64::from(own));
    service.own(&mut map, next, run);
    assert_eq!(u32::from(map[CellWord::from(0)]), base);
    assert_eq!(service.run_word(&map, next), run);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn own_shadows_a_reserved_word_and_preserves_the_prefix() {
    check_own(kani::any(), kani::any(), kani::any());
}

#[test]
fn own_at_dictionary_boundaries() {
    check_own(0, 1, u32::MAX);
    check_own(u32::MAX, 65_536, 0);
}

fn check_translation(first: u32, second: u32, absent: u32, unknown: u64) {
    let service = table();
    let missing = CellWord::from(u64::from(absent));
    let map = service.word_map(
        WordRenumbering(&[first, second].map(Half::from)),
        service.reserved_words(missing),
    );
    let words = [1, unknown, 0, 1].map(CellWord::from);
    let result = service.translate(&map, &words);
    let first_run = CellWord::from(u64::from(first));
    let second_run = CellWord::from(u64::from(second));
    assert_eq!(
        result.as_ref(),
        [second_run, missing, first_run, second_run]
    );
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn translation_preserves_order_and_maps_unknown_words_to_absence() {
    let unknown = kani::any::<u64>();
    kani::assume(unknown >= 2);
    check_translation(kani::any(), kani::any(), kani::any(), unknown);
}

#[test]
fn missing_words_include_wide_ids_with_valid_low_halves() {
    for unknown in [
        2,
        u64::from(u32::MAX),
        1 << u32::BITS,
        (1 << u32::BITS) + 1,
        u64::MAX,
    ] {
        check_translation(u32::MAX, 0, 17, unknown);
    }
}
