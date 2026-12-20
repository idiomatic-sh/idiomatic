use super::interface::TableServicePort;
use super::types as table;
use super::types::RowBuffer;
use crate::row_key::interface::RowKeyServicePort as _;
use crate::row_lookup::interface::RowLookupServicePort as _;
use crate::row_lookup::types::{IndexKey, IndexSpare};
use crate::table::errors::TableError;
use crate::table::schema::Shape;
use crate::table::types::{CellKind, CellWord, Half, NameText, ShapeColumn, WordRenumbering};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::panic;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use table::{NameText as TableNameText, ReservedWords, WordMap};

#[test]
fn counts_must_fit_the_selected_storage_width() {
    assert_eq!(table::Count(255).checked_fit::<u8>(), Some(u8::MAX));
    assert_eq!(table::Count(256).checked_fit::<u8>(), None);
    #[cfg(target_pointer_width = "64")]
    {
        let maximum = 0xffff_ffff_usize;
        assert_eq!(table::Count(maximum).ordinal(), u32::MAX);
        assert_eq!(table::Count(maximum + 1).checked_fit::<u32>(), None);
        assert_eq!(table::Count(maximum + 1).integer(), 4_294_967_296_i64);
    }
    let word = CellWord::from(0x0123_4567_89ab_cdef);
    assert_eq!(u32::from(word.high()), 0x0123_4567);
    assert_eq!(u32::from(word.low()), 0x89ab_cdef);
}

#[test]
fn a_word_map_answers_base_own_reserved_and_absent_words() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let absent = CellWord::from(999);
    let mut reserved = service.reserved_words(absent);
    service.reserve(&mut reserved, 0xffff_0017.into(), 401.into());
    service.reserve(&mut reserved, 0.into(), 400.into());
    let mut map = service.word_map(WordRenumbering(&[1, 7, 11].map(Half::from)), reserved);
    service.own(&mut map, 3.into(), 27.into());
    let earlier = map.clone();
    service.own(&mut map, 4.into(), 29.into());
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
                service.run_word(snapshot, raw.into()),
                expected.into(),
                "translation of {raw}"
            );
        }
    }
    assert_eq!(
        service.run_word(&earlier, 4.into()),
        absent,
        "previous slot retained its own prefix"
    );
}

#[test]
fn a_column_past_the_row_is_refused() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "b".to_owned().into(),
        kind: CellKind::Flag,
    }]);
    assert_eq!(
        service.column_number(&shape, NameText("a")),
        Err(TableError::NoSuchColumn {
            name: "a".to_owned().into(),
            shape
        }),
        "missing column and original shape"
    );
}

#[test]
fn column_name_literals_preserve_valid_utf8_in_const_contexts() {
    const EMPTY: NameText<'static> = TableNameText("");
    const ACCENT: NameText<'static> = TableNameText("café");
    assert_eq!(<&str>::from(EMPTY), "");
    assert_eq!(<&str>::from(ACCENT), "café");
}

#[test]
fn column_translation_preserves_duplicate_words_and_skips_empty_work() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let recorder = Recorder::default();
    let translator = crate::factory::new(
        recorder.clone(),
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let map = service.word_map(
        WordRenumbering(&[Half::from(7)]),
        service.reserved_words(99.into()),
    );
    assert_eq!(translator.translate(&map, &[]).0, Vec::<CellWord>::new());
    assert_eq!(
        translator
            .translate(&map, &[0_u64, 1, 0].map(CellWord::from))
            .0,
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
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let _reserved = service.reserved_words(CellWord::from(1_u64 << 32_u32));
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_reserved_file_word_is_refused() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let mut reserved = service.reserved_words(0.into());
    service.reserve(&mut reserved, CellWord::from(1_u64 << 32_u32), 1.into());
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_reserved_run_word_is_refused() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let mut reserved = service.reserved_words(0.into());
    service.reserve(&mut reserved, 0.into(), CellWord::from(1_u64 << 32_u32));
}

#[test]
#[should_panic(expected = "dictionary word exceeds a 32-bit identifier")]
fn oversized_owned_word_is_refused() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );
    let mut map = service.word_map(WordRenumbering(&[]), service.reserved_words(0.into()));
    service.own(&mut map, 0.into(), CellWord::from(1_u64 << 32_u32));
}

#[test]
fn overflowing_dictionary_ids_never_alias_an_existing_or_absent_slot() {
    let service = crate::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    );

    let overflow = CellWord::from(1_u64 << 32_u32);
    let max = CellWord::from(u64::from(u32::MAX));
    let mut reserved = service.reserved_words(max);
    service.reserve(&mut reserved, 0.into(), 7.into());
    for (file, run) in [(overflow, 1.into()), (0.into(), overflow)] {
        let failure = panic::catch_unwind(AssertUnwindSafe(|| {
            service.reserve(&mut reserved, file, run);
        }))
        .expect_err("overflow must fail");
        assert_eq!(
            failure
                .downcast_ref::<String>()
                .map(|message| message.contains("dictionary word exceeds a 32-bit identifier")),
            Some(true)
        );
    }
    let mut map = service.word_map(WordRenumbering(&[]), reserved);
    let failure = panic::catch_unwind(AssertUnwindSafe(|| {
        service.own(&mut map, 0.into(), overflow);
    }))
    .expect_err("overflow must fail");
    assert_eq!(
        failure
            .downcast_ref::<String>()
            .map(|message| message.contains("dictionary word exceeds a 32-bit identifier")),
        Some(true)
    );
    assert_eq!(service.run_word(&map, 0.into()), 7.into());
    assert_eq!(service.run_word(&map, overflow), max);
    service.own(&mut map, 0.into(), max);
    assert_eq!(service.run_word(&map, 0.into()), max);
}

fn check(service: impl TableServicePort, second: impl TableServicePort) {
    let prefix = WordMap {
        prefix: vec![11.into()],
        reserved: ReservedWords {
            absent: 9.into(),
            words: Arc::default(),
        },
    };
    let appended = WordMap {
        prefix: vec![11.into(), 17.into()],
        reserved: ReservedWords {
            absent: 9.into(),
            words: Arc::default(),
        },
    };
    let mut dictionary = prefix;
    assert_ne!(dictionary, appended);
    service.own(&mut dictionary, 1.into(), 17.into());
    assert_eq!(dictionary, appended);
    let empty = ReservedWords {
        absent: 9.into(),
        words: Arc::default(),
    };
    assert_eq!(service.reserved_words(9.into()), empty);
    let expected = ReservedWords {
        absent: 9.into(),
        words: Arc::new([(7.into(), 13.into())].into_iter().collect()),
    };
    let mut reserved = empty;
    assert_ne!(reserved, expected);
    service.reserve(&mut reserved, 7.into(), 13.into());
    assert_eq!(reserved, expected);
    let initial = WordMap {
        prefix: vec![11.into()],
        reserved: expected.clone(),
    };
    assert_eq!(
        service.word_map(WordRenumbering(&[11.into()]), reserved),
        initial
    );
    assert_eq!(service.run_word(&initial, 7.into()), 13.into());
    assert_eq!(
        service
            .translate(&appended, &[0, 1, 7, 10].map(CellWord::from))
            .0,
        [11, 17, 9, 9].map(CellWord::from)
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "x".to_owned().into(),
        kind: CellKind::Flag,
    }]);
    assert_eq!(service.column_number(&shape, "x".into()), Ok(0.into()));
    assert_eq!(
        service.column_number(&shape, "y".into()),
        Err(TableError::NoSuchColumn {
            name: "y".to_owned().into(),
            shape
        })
    );
    assert_eq!(
        service.row_key().first_rows(
            [[1, 1].map(CellWord::from).into_iter()].into_iter(),
            2.into(),
            &mut RowBuffer::default(),
            &mut RowBuffer::default()
        ),
        1.into()
    );
    assert_eq!(
        second.row_lookup().key_of([CellWord::from(72)].into_iter()),
        72.into()
    );
}
#[test]
fn selects_the_configured_worker_operations() {
    check(
        super::factory::new(
            Off,
            crate::row_key::factory::new(Off),
            crate::row_lookup::factory::new(Off, IndexSpare::default()),
        ),
        super::factory::new(
            Off,
            crate::row_key::factory::new(Off),
            crate::row_lookup::factory::new(Off, IndexSpare::default()),
        ),
    );
}

#[test]
fn configured_children_keep_independent_recorders() {
    let keys = Recorder::default();
    let indexes = Recorder::default();
    let service = super::factory::new(
        Off,
        crate::row_key::factory::new(keys.clone()),
        crate::row_lookup::factory::new(indexes.clone(), IndexSpare::default()),
    );
    let input = [2, 7, 2];
    let mut kept = RowBuffer::default();
    assert_eq!(
        service.clone().row_key().first_rows(
            [input.map(CellWord::from).into_iter()].into_iter(),
            3.into(),
            &mut RowBuffer::default(),
            &mut kept
        ),
        2.into()
    );
    assert_eq!(kept.0, [0, 1].map(table::RowNumber::from));
    let mut lookup = service.row_lookup();
    let built = lookup.build(input.map(IndexKey::from).into_iter());
    assert_eq!(
        lookup.get(&built, 2.into()).0,
        [0, 2].map(table::RowNumber::from)
    );
    let worker = std::thread::current().id();
    let groups = keys.snapshot().expect("closed grouping measurements");
    let postings = indexes.snapshot().expect("closed lookup measurements");
    let group_points = &groups.threads[&worker].points;
    let index_points = &postings.threads[&worker].points;
    assert_eq!(group_points.len(), 1);
    assert_eq!(index_points.len(), 1);
    assert_eq!(group_points["table.row_key.first_rows"].calls, 1);
    assert_eq!(index_points["table.row_lookup.build"].counts["rows_in"], 3);
}
