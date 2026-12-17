//! Compare distinct spelling identities and the full signed range of compound keys.
use super::interface::OrderedMatchGroupsServicePort;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::item_test::outcomes;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, OrderedMatchRows,
};
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMatchKeysServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort as _;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::errors::NoColumnNamedFault;
use crate::run::service_test::ScanRecorder;
use crate::test_tables::{TestTable, TestWriter};
use crate::{operands::types::AsOfBound, operator_catalog::errors::OperatorFault};
use instrumentation::Instruments as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;

#[test]
fn equal_reserved_spellings_are_one_key_and_do_not_hide_a_duplicate() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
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
    let keys = Recorder::default();
    check(&super::factory::new(
        ScanRecorder {
            scope: "groups",
            events: kit.clone(),
        },
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(keys.clone()),
    ));
    let snapshot = kit.snapshot().expect("all grouping spans closed");
    let label =
        "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs";
    assert!(
        keys.snapshot()
            .unwrap()
            .threads
            .values()
            .all(|thread| !thread.points.contains_key(label))
    );
    let point = &snapshot.threads[&std::thread::current().id()].points[label];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

fn check(
    owner: &(impl OrderedMatchGroupsServicePort + ObservationServicePort<Kit = ScanRecorder> + Sync),
) {
    assert_eq!(owner.operation_observer().scope, "groups");
    let selected = owner.group_policy();
    let shape: Shape = ["major", "minor", "order", "id"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        })
        .to_vec()
        .into();
    let rows = [
        [i64::MAX, 0, 0, 0],
        [i64::MIN, i64::MAX, 0, 1],
        [i64::MIN, i64::MIN, 0, 2],
        [-1, i64::MAX, 0, 3],
        [0, -1, 0, 4],
    ];
    let stored = rows.map(|row| row.map(i64::cast_unsigned));
    let table = TestTable::from_rows(
        &shape,
        &stored.iter().map(<[u64; 4]>::as_slice).collect::<Vec<_>>(),
    );
    let later = stored.map(|[major, minor, _, id]| [major, minor, 1, id]);
    let right = TestTable::from_rows(
        &shape,
        &later.iter().map(<[u64; 4]>::as_slice).collect::<Vec<_>>(),
    );
    let order: ColumnName = "order".to_owned().into();
    let keys = ["major", "minor"].map(|name| name.to_owned().into());
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let left_reader = table.reader();
    let right_reader = right.reader();
    let left = Input {
        shape: &shape,
        keys: &keys,
        order: &order,
    };
    let right_input = Input {
        shape: &shape,
        keys: &keys,
        order: &order,
    };

    let projection = [Side::Left, Side::Right].map(|side| OutputColumn {
        name: "id".to_owned().into(),
        side,
        column: "id".to_owned().into(),
    });
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let binding = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        owner,
        groups,
        CompositeProbeReader::default(),
    );
    let mut matched = TestWriter::new(&crate::test_dispatch::numeric_shape(2));
    {
        let mut session = pairs::open(&binding, &left_reader, &right_reader, [], &mut matched);
        assert!(std::ptr::eq(session.matcher().group_policy(), selected));
        let mut service = pairs::ordered_pair(&mut session);
        check_pair(
            &mut service,
            &left,
            &right_input,
            &projection,
            Pairing::Consume(&dictionary),
        );
    }
    assert_eq!(
        matched.finish().rows_as_words(),
        [[2, 2], [1, 1], [3, 3], [4, 4], [0, 0]]
    );
    let snapshot = owner
        .operation_observer()
        .events
        .snapshot()
        .expect("the selected observer closed");
    let spans = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(spans["ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"].calls,1);
    let mut writer = TestWriter::new(&Shape::from(Vec::new()));
    {
        let mut session = pairs::open(&binding, &left_reader, &right_reader, [], &mut writer);
        assert!(std::ptr::eq(session.matcher().group_policy(), selected));
        let mut service = pairs::ordered_pair(&mut session);
        check_pair(
            &mut service,
            &left,
            &right_input,
            &[],
            Pairing::Nearest(AsOfBound::After),
        );
    }
    assert_eq!(writer.finish().rows_as_words(), vec![Vec::<u64>::new(); 5]);
}

#[test]
fn pair_rows_reports_group_faults_without_observing_nearest_queries() {
    let kit = Recorder::default();
    let pair_kit = Recorder::default();
    let owner = super::factory::new(
        kit.clone(),
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(kit.clone()),
    );
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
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
    let project = |name: &str, kind, rows: &[&[u64]], pairing, output: &[OutputColumn]| {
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
        let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
        let binding = crate::operator_catalog::concepts::paired_columns::factory::new(
            pair_kit.clone(),
            &owner,
            groups,
            CompositeProbeReader::default(),
        );
        let mut writer = TestWriter::new(&Shape::from(Vec::new()));
        let left_reader = left.reader();
        let right_reader = right.reader();
        let mut session = pairs::open(&binding, &left_reader, &right_reader, [], &mut writer);
        let _attempt = session.recorder().span("pair.attempt".into());
        pairs::ordered_pair(&mut session).pair_rows(
            &Input {
                shape: &shape,
                keys: &[name.to_owned().into()],
                order: &order,
            },
            &Input {
                shape: &right_shape,
                keys: std::slice::from_ref(&key),
                order: &order,
            },
            output,
            pairing,
            FileScope::All,
        )
    };
    let attempt =
        |name: &str, kind, rows: &[&[u64]], pairing| project(name, kind, rows, pairing, &[]);
    let consume = Pairing::Consume(&dictionary);
    let rows: [&[u64]; 1] = [&[1, 2]];
    assert_eq!(attempt("key", CellKind::Number, &rows, consume), Ok(()));
    assert_eq!(
        attempt("key", CellKind::Symbol, &rows, consume),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        attempt("unknown", CellKind::Number, &rows, consume),
        Err(missing_column("unknown", shape.clone()))
    );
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
    let missing = OutputColumn {
        name: "projected".to_owned().into(),
        side: Side::Right,
        column: "missing".to_owned().into(),
    };
    assert_eq!(
        project("key", CellKind::Number, &rows, consume, &[missing]),
        Err(missing_column("missing", shape))
    );
    check_group_and_pair_recorders(&kit, &pair_kit);
}

fn missing_column(name: &str, shape: Shape) -> OperatorFault {
    OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: name.to_owned().into(),
        shape,
    }))
}

fn check_group_and_pair_recorders(kit: &Recorder, pair_kit: &Recorder) {
    let snapshot = kit.snapshot().expect("every grouped match exits cleanly");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 3);
    let projection =
        "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::bind_projection";
    assert!(
        snapshot
            .threads
            .values()
            .all(|thread| !thread.points.contains_key(projection))
    );
    let pair = pair_kit.snapshot().expect("paired scan closed");
    let bindings = &pair.threads[&std::thread::current().id()].points[projection];
    assert_eq!(bindings.calls, 6);
    assert_eq!(bindings.outcomes["Failed"], 1);
    assert_eq!(bindings.outcomes["Succeeded"], 5);
    assert_eq!(
        pair.threads[&std::thread::current().id()].points["pair.attempt"].calls,
        6
    );
    assert!(pair.threads.values().all(|thread| {
        !thread.points.contains_key(
        "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"
    )
    }));
}

fn check_pair(
    service: &mut impl OrderedPairServicePort,
    left: &Input<'_>,
    right: &Input<'_>,
    output: &[OutputColumn],
    pairing: Pairing<'_>,
) {
    let invalid = Input {
        keys: &[],
        shape: right.shape,
        order: right.order,
    };
    assert_eq!(
        service.pair_rows(left, &invalid, output, pairing, FileScope::All),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        service.pair_rows(left, right, output, pairing, FileScope::All),
        Ok(())
    );
}

/// A replacement merger that emits only the first eligible pair.
#[derive(Clone)]
struct FirstMatch<M>(M);
impl<M: OrderedMatchKeysServicePort> OrderedMatchKeysServicePort for FirstMatch<M> {
    fn merge_keys<'a, K>(
        &'a self,
        left: &'a [OrderedKey<K>],
        right: &'a [OrderedKey<K>],
    ) -> Result<impl Iterator<Item = OrderedMatchRows> + 'a, OperatorFault>
    where
        K: Ord + 'a,
    {
        Ok(self.0.merge_keys(left, right)?.take(1))
    }
}

#[test]
fn selected_merger_controls_the_rows_written_from_the_bound_pair() {
    let shape = crate::test_dispatch::numeric_shape(2);
    let left = TestTable::from_rows(&shape, &[&[7, 3], &[7, 1]]);
    let right = TestTable::from_rows(&shape, &[&[7, 4], &[7, 2]]);
    let source = Input {
        shape: &shape,
        keys: &["0".to_owned().into()],
        order: &"1".to_owned().into(),
    };
    let output = [Side::Left, Side::Right].map(|side| OutputColumn {
        name: "order".to_owned().into(),
        side,
        column: "1".to_owned().into(),
    });
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let kit = Recorder::default();
    let keys = crate::operator_catalog::concepts::ordered_match_keys::factory::new(kit.clone());
    let owner = super::factory::new(Off, FirstMatch(keys));
    let groups = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let binding = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        &owner,
        groups,
        CompositeProbeReader::default(),
    );
    let mut writer = TestWriter::new(&shape);
    {
        let lhs = left.reader();
        let rhs = right.reader();
        let mut session = pairs::open(&binding, &lhs, &rhs, [], &mut writer);
        assert!(std::ptr::eq(
            session.matcher().group_policy(),
            owner.group_policy()
        ));
        pairs::ordered_pair(&mut session)
            .pair_rows(
                &source,
                &source,
                &output,
                Pairing::Consume(&dictionary),
                FileScope::All,
            )
            .unwrap();
    }
    assert_eq!(writer.finish().rows_as_words(), [[1, 2]]);
    let snapshot = kit
        .snapshot()
        .expect("shortened iterator closes the original merge span");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let merge =
        "ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys";
    assert_eq!(points[merge].calls, 1);
    assert!(!points[merge].outcomes.contains_key("Succeeded"));
}
