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
