use crate::table::service as table;
use crate::{CellKind, CellWord, Half, Shape, ShapeColumn, TableError, WordRenumbering};

#[test]
fn a_word_map_answers_base_own_reserved_and_absent_words() {
    let absent = CellWord::from(999);
    let mut reserved = table::reserved_words(absent);
    table::reserve(&mut reserved, 0xffff_0017.into(), 401.into());
    table::reserve(&mut reserved, 0.into(), 400.into());
    let mut map = table::word_map(WordRenumbering(&[1, 7, 11].map(Half::from)), reserved);
    table::own(&mut map, 3.into(), 27.into());
    let earlier = map.clone();
    table::own(&mut map, 4.into(), 29.into());
    for snapshot in [&map, &map.clone()] {
        for (raw, expected) in [
            (0, 1),
            (1, 7),
            (2, 11),
            (3, 27),
            (4, 29),
            (0xffff_0017, 401),
            (u64::from(u32::MAX), 999),
            (5, 999),
            (1_u64 << 32_u32, 999),
        ] {
            assert_eq!(
                table::run_word(snapshot, raw.into()),
                expected.into(),
                "translation of {raw}"
            );
        }
    }
    assert_eq!(
        table::run_word(&earlier, 4.into()),
        absent,
        "previous slot retained its own prefix"
    );
}

#[test]
fn a_column_past_the_row_is_refused() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "b".to_owned().into(),
        kind: CellKind::Flag,
    }]);
    assert_eq!(
        table::column_number(&shape, table::name_literal(b"a")),
        Err(TableError::NoSuchColumn {
            name: "a".to_owned().into(),
            shape
        }),
        "missing column and original shape"
    );
}

#[test]
fn column_name_literals_preserve_valid_utf8_in_const_contexts() {
    const EMPTY: crate::NameText<'static> = table::name_literal(b"");
    const ACCENT: crate::NameText<'static> = table::name_literal(b"caf\xc3\xa9");
    assert_eq!(<&str>::from(EMPTY), "");
    assert_eq!(<&str>::from(ACCENT), "café");
}

#[test]
fn invalid_column_name_bytes_are_refused() {
    let failure = std::panic::catch_unwind(|| table::name_literal(&[0xff]))
        .expect_err("invalid bytes must not produce a column name");
    assert_eq!(failure.downcast_ref::<&str>(), Some(&"names must be UTF-8"));
}

#[test]
fn column_translation_preserves_duplicate_words_and_skips_empty_work() {
    let recorder = instrumentation::recording::Recorder::default();
    let translator = table::WordTranslator::new(recorder.clone());
    let map = table::word_map(
        WordRenumbering(&[Half::from(7)]),
        table::reserved_words(99.into()),
    );
    assert_eq!(translator.translate(&map, &[]), Vec::<CellWord>::new());
    assert_eq!(
        translator.translate(&map, &[0_u64, 1, 0].map(CellWord::from)),
        [7_u64, 99, 7].map(CellWord::from)
    );
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["table.word_map.translate"].calls,
        1
    );
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_absent_word_is_refused() {
    let _reserved = table::reserved_words(CellWord::from(1_u64 << 32_u32));
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_reserved_file_word_is_refused() {
    let mut reserved = table::reserved_words(0.into());
    table::reserve(&mut reserved, CellWord::from(1_u64 << 32_u32), 1.into());
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_reserved_run_word_is_refused() {
    let mut reserved = table::reserved_words(0.into());
    table::reserve(&mut reserved, 0.into(), CellWord::from(1_u64 << 32_u32));
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_owned_word_is_refused() {
    let mut map = table::word_map(WordRenumbering(&[]), table::reserved_words(0.into()));
    table::own(&mut map, 0.into(), CellWord::from(1_u64 << 32_u32));
}

#[test]
fn overflowing_dictionary_ids_never_alias_an_existing_or_absent_slot() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let overflow = CellWord::from(1_u64 << 32_u32);
    let max = CellWord::from(u64::from(u32::MAX));
    let mut reserved = table::reserved_words(max);
    table::reserve(&mut reserved, 0.into(), 7.into());
    for (file, run) in [(overflow, 1.into()), (0.into(), overflow)] {
        assert!(
            catch_unwind(AssertUnwindSafe(|| {
                table::reserve(&mut reserved, file, run);
            }))
            .is_err()
        );
    }
    let mut map = table::word_map(WordRenumbering(&[]), reserved);
    assert!(
        catch_unwind(AssertUnwindSafe(|| {
            table::own(&mut map, 0.into(), overflow);
        }))
        .is_err()
    );
    assert_eq!(table::run_word(&map, 0.into()), 7.into());
    assert_eq!(table::run_word(&map, overflow), max);
    table::own(&mut map, 0.into(), max);
    assert_eq!(table::run_word(&map, 0.into()), max);
}
