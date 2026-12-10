//! Compare distinct spelling identities and the full signed range of compound keys.
use crate::operator_catalog::collections::operators::ordered_match::{
    item::Pairing, item_test::outcomes, types::Input,
};
use crate::{OperatorFault, test_tables::TestTable};
use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};

#[test]
fn equal_reserved_spellings_are_one_key_and_do_not_hide_a_duplicate() {
    use ryo_symbols::Intern as _;
    let mut words = ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let first = i64::from(u32::from(words.intern(b"same".as_slice().into())));
    let alias = i64::from(u32::from(words.reserve(b"same".as_slice().into())));
    assert_ne!(first, alias);
    assert_eq!(
        outcomes(
            &[(first, 4)],
            &[(alias, 9)],
            CellKind::Symbol,
            Pairing::Consume(&words),
            None
        ),
        Ok(vec![(4, 9)])
    );
    assert_eq!(
        outcomes(
            &[(first, 4), (alias, 4)],
            &[(first, 9)],
            CellKind::Symbol,
            Pairing::Consume(&words),
            None
        ),
        Err(OperatorFault::DuplicateOrder)
    );
}

#[test]
fn numeric_pair_orders_each_component_across_its_entire_signed_range() {
    let shape: Shape = ["major", "minor", "order"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        })
        .to_vec()
        .into();
    let rows = [
        [i64::MAX, 0, 0],
        [i64::MIN, i64::MAX, 0],
        [i64::MIN, i64::MIN, 0],
        [-1, i64::MAX, 0],
        [0, -1, 0],
    ];
    let stored = rows.map(|row| row.map(i64::cast_unsigned));
    let table = TestTable::from_rows(
        &shape,
        &stored.iter().map(<[u64; 3]>::as_slice).collect::<Vec<_>>(),
    );
    let order: ColumnName = "order".to_owned().into();
    let reader = table.reader();
    let input = Input {
        rows: &reader,
        shape: &shape,
        keys: &[],
        order: &order,
    };
    let mut opened = crate::operator_catalog::concepts::columns::service::opened_columns();
    let sorted = super::service::numeric_pair(&input, [0.into(), 1.into()], &mut opened).unwrap();
    assert_eq!(
        sorted
            .into_iter()
            .map(|entry| u32::from(entry.point.1))
            .collect::<Vec<_>>(),
        [2, 1, 3, 4, 0]
    );
}
