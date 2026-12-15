use crate::table::{
    errors::TableError,
    interface::TableServicePort,
    schema::Shape,
    types as table,
    types::{CellKind, CellWord, ShapeColumn, WordRenumbering},
};
use std::sync::Arc;
fn check(service: &impl TableServicePort) {
    let prefix = table::WordMap::from(table::FileDictionary {
        prefix: vec![11.into()],
        reserved: table::ReservedWords::from(table::ReservedDictionary {
            absent: 9.into(),
            words: Arc::default(),
        }),
    });
    let appended = table::WordMap::from(table::FileDictionary {
        prefix: vec![11.into(), 17.into()],
        reserved: table::ReservedWords::from(table::ReservedDictionary {
            absent: 9.into(),
            words: Arc::default(),
        }),
    });
    let mut dictionary = prefix;
    assert_ne!(dictionary, appended);
    service.own(&mut dictionary, 1.into(), 17.into());
    assert_eq!(dictionary, appended);
    let empty = table::ReservedWords::from(table::ReservedDictionary {
        absent: 9.into(),
        words: Arc::default(),
    });
    assert_eq!(service.reserved_words(9.into()), empty);
    let expected = table::ReservedWords::from(table::ReservedDictionary {
        absent: 9.into(),
        words: Arc::new([(7.into(), 13.into())].into_iter().collect()),
    });
    let mut reserved = empty;
    assert_ne!(reserved, expected);
    service.reserve(&mut reserved, 7.into(), 13.into());
    assert_eq!(reserved, expected);
    let initial = table::WordMap::from(table::FileDictionary {
        prefix: vec![11.into()],
        reserved: expected.clone(),
    });
    assert_eq!(
        service.word_map(WordRenumbering(&[11.into()]), reserved),
        initial
    );
    assert_eq!(service.run_word(&initial, 7.into()), 13.into());
    assert_eq!(
        service.translate(&appended, &[0, 1, 7, 10].map(CellWord::from)),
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
}

#[test]
fn table_operations_share_the_dictionary_contract() {
    use crate::row_lookup::types::IndexSpare;
    use instrumentation::Off;
    check(&super::super::super::factory::new(
        Off,
        crate::row_key::factory::new(Off),
        crate::row_lookup::factory::new(Off, IndexSpare::default()),
    ));
}
