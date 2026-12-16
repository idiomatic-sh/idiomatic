//! Compare distinct spelling identities and the full signed range of compound keys.
use super::interface::OrderedMatchGroupsServicePort;
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::collections::operators::ordered_match::item_test::outcomes;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::test_tables::{TestTable, TestWriter};
use crate::{operands::types::AsOfBound, operator_catalog::errors::OperatorFault};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

#[test]
fn equal_reserved_spellings_are_one_key_and_do_not_hide_a_duplicate() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut words = fixture_words.layer(&FrozenDictionary::default());
    let first = i64::from(u32::from(
        fixture_words.intern(&mut words, b"same".as_slice().into()),
    ));
    let alias = i64::from(u32::from(
        fixture_words.reserve(&mut words, b"same".as_slice().into()),
    ));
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
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
    check(&owner);
    let snapshot = kit.snapshot().expect("all grouping spans closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

fn check(owner: &(impl OrderedMatchGroupsServicePort + ObservationServicePort<Kit = Recorder>)) {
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
    let later = stored.map(|[major, minor, _]| [major, minor, 1]);
    let right = TestTable::from_rows(
        &shape,
        &later.iter().map(<[u64; 3]>::as_slice).collect::<Vec<_>>(),
    );
    let order: ColumnName = "order".to_owned().into();
    let keys = ["major", "minor"].map(|name| name.to_owned().into());
    let dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let left_reader = table.reader();
    let right_reader = right.reader();
    let left = Input {
        rows: &left_reader,
        shape: &shape,
        keys: &keys,
        order: &order,
    };
    let right_input = Input {
        rows: &right_reader,
        shape: &shape,
        keys: &keys,
        order: &order,
    };
    let mut matched = Vec::new();
    assert_eq!(
        owner.consume_inputs(
            &left,
            &right_input,
            &mut OpenedColumns::default(),
            &mut OpenedColumns::default(),
            &dictionary,
            |first, second| matched.push((u32::from(first), u32::from(second)))
        ),
        Ok(())
    );
    assert_eq!(matched, [(2, 2), (1, 1), (3, 3), (4, 4), (0, 0)]);
    let snapshot = owner
        .operation_observer()
        .snapshot()
        .expect("the selected observer closed");
    let spans = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(spans["ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"].calls,1);
    let mut writer = TestWriter::new(&Shape::from(Vec::new()));
    assert_eq!(
        owner.pair_rows(
            &left,
            &right_input,
            &[],
            Pairing::Nearest(AsOfBound::After),
            FileScope::All,
            &mut writer
        ),
        Ok(())
    );
    assert_eq!(writer.finish().rows_as_words(), vec![Vec::<u64>::new(); 5]);
}

#[test]
fn pair_rows_reports_group_faults_without_observing_nearest_queries() {
    let kit = Recorder::default();
    let owner = super::factory::new(kit.clone());
    let dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let key: ColumnName = "key".to_owned().into();
    let order: ColumnName = "order".to_owned().into();
    let shape = Shape::from(vec![
        ShapeColumn {
            name: key.clone(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: order.clone(),
            kind: CellKind::Number,
        },
    ]);
    let attempt = |name: &str, kind, rows: &[&[u64]], pairing| {
        let right_shape = Shape::from(vec![
            ShapeColumn {
                name: key.clone(),
                kind,
            },
            ShapeColumn {
                name: order.clone(),
                kind: CellKind::Number,
            },
        ]);
        let left = TestTable::from_rows(&shape, rows);
        let right = TestTable::from_rows(&right_shape, &[&[1, 3]]);
        owner.pair_rows(
            &Input {
                rows: &left.reader(),
                shape: &shape,
                keys: &[name.to_owned().into()],
                order: &order,
            },
            &Input {
                rows: &right.reader(),
                shape: &right_shape,
                keys: std::slice::from_ref(&key),
                order: &order,
            },
            &[],
            pairing,
            FileScope::All,
            &mut TestWriter::new(&Shape::from(Vec::new())),
        )
    };
    let consume = Pairing::Consume(&dictionary);
    let rows: [&[u64]; 1] = [&[1, 2]];
    assert_eq!(attempt("key", CellKind::Number, &rows, consume), Ok(()));
    assert_eq!(
        attempt("key", CellKind::Symbol, &rows, consume),
        Err(OperatorFault::ShapeMismatch)
    );
    assert!(matches!(
        attempt("unknown", CellKind::Number, &rows, consume),
        Err(OperatorFault::NoColumnNamed(_))
    ));
    assert_eq!(
        attempt("key", CellKind::Number, &[&[1, 2], &[1, 2]], consume),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(
        attempt(
            "key",
            CellKind::Number,
            &rows,
            Pairing::Nearest(AsOfBound::After)
        ),
        Ok(())
    );
    let snapshot = kit.snapshot().expect("every grouped match exits cleanly");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 3);
}
