//! Verify the historical partition hash and physical-column ordering.
use super::schema::Key;
use crate::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{OutputShape, SidedOutput};
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::test_kernels::PriorTrace;
use crate::test_tables::{PORTS, PortCall, Store, TestTable, TestWriter};
use crate::{operands::types::AsOfBound, operands::types::OutputColumn, operands::types::Side};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use rustc_hash::FxHasher;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::row_key::types::InlineKey;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::hash::{BuildHasher as _, BuildHasherDefault};
use std::sync::Arc;

#[test]
fn borrowing_keys_preserves_the_historical_hash_for_each_width_and_order() {
    let shape = Shape::from(
        (0_u32..12)
            .map(|n| ShapeColumn {
                name: n.to_string().into(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    let words = [0, 11, 93, 12, 48, 62, 3, 9, u64::MAX, 0, 11, 54];
    let table = TestTable::from_rows(&shape, &[&words]);
    let reader = table.reader();
    let hasher = BuildHasherDefault::<FxHasher>::default();
    for width in 0..=12 {
        let columns = (0..width).rev().map(ColumnNumber::from).collect::<Vec<_>>();
        let stored = words
            .iter()
            .take(columns.len())
            .rev()
            .copied()
            .map(CellWord::from)
            .collect::<Vec<_>>();
        let historical = InlineKey::from(stored.as_slice());
        assert_eq!(
            hasher.hash_one(&historical),
            hasher.hash_one(Key {
                columns: &reader.cursors(&columns),
                row: 0.into()
            })
        );
    }
}

#[test]
fn composite_matches_and_as_of_bind_each_key_once_per_input() {
    let shape: Shape = [
        ("flag", CellKind::Flag),
        ("group", CellKind::Number),
        ("order", CellKind::Number),
    ]
    .map(|(name, kind)| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    })
    .to_vec()
    .into();
    let keys = ["flag", "group"].map(|name| name.to_owned().into());
    let order: ColumnName = "order".to_owned().into();
    let output = [
        (Side::Left, "left_flag", "flag"),
        (Side::Left, "left_group", "group"),
        (Side::Left, "left_order", "order"),
        (Side::Right, "next", "order"),
        (Side::Right, "next_again", "order"),
        (Side::Right, "right_group", "group"),
    ]
    .map(|(side, alias, column)| OutputColumn {
        name: alias.to_owned().into(),
        side,
        column: column.to_owned().into(),
    });
    let output_shape = OutputShape::try_from(SidedOutput {
        inputs: &[&shape, &shape],
        output: &output,
    })
    .map(Shape::from)
    .expect("valid projection");
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let store = Store::<true>::default();
    for count in [1_u64, 64] {
        let make_table = |offset| {
            let rows: Vec<_> = (0..count)
                .rev()
                .map(|i| [i % 2, i % 3, i * 2 + offset])
                .collect();
            TestTable::from_rows(
                &shape,
                &rows.iter().map(<[u64; 3]>::as_slice).collect::<Vec<_>>(),
            )
        };
        let left = make_table(0);
        let right = make_table(1);
        for pairing in [
            Pairing::Consume(&dictionary),
            Pairing::Nearest(AsOfBound::After),
        ] {
            let mut writer = TestWriter::new(&output_shape);
            let bindings = crate::run_factory::paired_columns(Off);
            let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
            {
                let left_reader = store.read(&left);
                let right_reader = store.read(&right);
                let mut active =
                    pairs::open(&bindings, &left_reader, &right_reader, [], &mut writer);
                pairs::ordered_pair(&mut active)
                    .pair_rows(
                        &Input {
                            shape: &shape,
                            keys: &keys,
                            order: &order,
                        },
                        &Input {
                            shape: &shape,
                            keys: &keys,
                            order: &order,
                        },
                        &output,
                        pairing,
                        FileScope::All,
                    )
                    .expect("paired every group");
            }
            let calls = PORTS.take().expect("trace started");
            let mut rows = writer.finish().rows_as_words();
            rows.sort_unstable_by_key(|row| row[2]);
            assert_eq!(
                rows,
                (0..count)
                    .map(|i| vec![i % 2, i % 3, i * 2, i * 2 + 1, i * 2 + 1, i % 3])
                    .collect::<Vec<_>>()
            );
            for table in [&left, &right] {
                assert_bindings(table, &calls, &[0, 1, 2]);
            }
        }
    }
}

#[test]
fn specialized_ordered_matches_bind_shared_key_and_order_columns_once() {
    let symbols = crate::kernel_fixture::symbols(Off);
    let mut dictionary = symbols.layer(&FrozenDictionary::default());
    let alpha = u64::from(u32::from(
        symbols.intern(&mut dictionary, "alpha".as_bytes().into()),
    ));
    let beta = u64::from(u32::from(
        symbols.intern(&mut dictionary, "beta".as_bytes().into()),
    ));
    let shape: Shape = [
        ("word", CellKind::Symbol),
        ("first", CellKind::Number),
        ("second", CellKind::Number),
        ("order", CellKind::Number),
    ]
    .map(|(name, kind)| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    })
    .to_vec()
    .into();
    let left = TestTable::from_rows(&shape, &[&[alpha, 1, 10, 0], &[beta, 2, 20, 2]]);
    let right = TestTable::from_rows(&shape, &[&[alpha, 1, 10, 1], &[beta, 2, 20, 3]]);
    let order: ColumnName = "order".to_owned().into();
    let store = Store::<true>::default();
    let cases: [(&[&str], &[u32]); 3] = [
        (&["word"], &[0, 3]),
        (&["first"], &[1, 3]),
        (&["first", "second"], &[1, 2, 3]),
    ];
    for (key_names, expected_columns) in cases {
        let keys = key_names
            .iter()
            .map(|name| (*name).to_owned().into())
            .collect::<Vec<ColumnName>>();
        let mut output = keys
            .iter()
            .map(|key| OutputColumn {
                name: format!("l_{}", key.as_ref()).into(),
                side: Side::Left,
                column: key.clone(),
            })
            .collect::<Vec<_>>();
        output.push(OutputColumn {
            name: "l_order".to_owned().into(),
            side: Side::Left,
            column: order.clone(),
        });
        output.push(OutputColumn {
            name: "r_order".to_owned().into(),
            side: Side::Right,
            column: order.clone(),
        });
        let output_shape = OutputShape::try_from(SidedOutput {
            inputs: &[&shape, &shape],
            output: &output,
        })
        .map(Shape::from)
        .expect("valid projection");
        let mut writer = TestWriter::new(&output_shape);
        let bindings = crate::run_factory::paired_columns(Off);
        let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
        {
            let left_reader = store.read(&left);
            let right_reader = store.read(&right);
            let mut active = pairs::open(&bindings, &left_reader, &right_reader, [], &mut writer);
            pairs::ordered_pair(&mut active)
                .pair_rows(
                    &Input {
                        shape: &shape,
                        keys: &keys,
                        order: &order,
                    },
                    &Input {
                        shape: &shape,
                        keys: &keys,
                        order: &order,
                    },
                    &output,
                    Pairing::Consume(&dictionary),
                    FileScope::All,
                )
                .expect("specialized match succeeds");
        }
        let calls = PORTS.take().expect("trace started");
        let expected: Vec<_> = [([alpha, 1, 10, 0], 1), ([beta, 2, 20, 2], 3)]
            .into_iter()
            .map(|(words, next)| {
                expected_columns
                    .iter()
                    .map(|&column| words[usize::try_from(column).expect("test ordinal")])
                    .chain([next])
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(writer.finish().rows_as_words(), expected);
        for table in [&left, &right] {
            assert_bindings(table, &calls, expected_columns);
        }
    }
}

/// Each distinct ordinal opens exactly once, and unused columns stay unopened.
fn assert_bindings(table: &TestTable, calls: &[PortCall], expected: &[u32]) {
    let address = Arc::as_ptr(table.as_ref()).addr();
    assert!(calls.contains(&PortCall::Read(address)));
    assert!(!calls.contains(&PortCall::Cell(address)));
    let mut bound = calls
        .iter()
        .filter_map(|call| {
            if let PortCall::Column(id, column) = call
                && *id == address
            {
                Some(u32::from(*column))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    bound.sort_unstable();
    assert_eq!(bound, expected);
}

#[test]
fn as_of_with_excluded_files_binds_each_column_once() {
    let file_shape: Shape = [
        ("file", CellKind::File),
        ("order", CellKind::Number),
        ("unused", CellKind::Number),
    ]
    .map(|(name, kind)| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    })
    .to_vec()
    .into();
    let left = TestTable::from_rows(&file_shape, &[&[1, 10, 99], &[2, 10, 99]]);
    let right = TestTable::from_rows(&file_shape, &[&[1, 20, 99], &[2, 25, 99]]);
    let keys = [ColumnName::from("file".to_owned())];
    let order = ColumnName::from("order".to_owned());
    let output = [
        OutputColumn {
            name: "file".to_owned().into(),
            side: Side::Left,
            column: "file".to_owned().into(),
        },
        OutputColumn {
            name: "next".to_owned().into(),
            side: Side::Right,
            column: order.clone(),
        },
    ];
    let output_shape = OutputShape::try_from(SidedOutput {
        inputs: &[&file_shape, &file_shape],
        output: &output,
    })
    .map(Shape::from)
    .expect("valid shape");
    let store = Store::<true>::default();
    let excluded = [CellWord::from(1)];
    let mut writer = TestWriter::new(&output_shape);
    let bindings = crate::run_factory::paired_columns(Off);
    let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
    {
        let left_reader = store.read(&left);
        let right_reader = store.read(&right);
        let mut active = pairs::open(&bindings, &left_reader, &right_reader, [], &mut writer);
        pairs::ordered_pair(&mut active)
            .pair_rows(
                &Input {
                    shape: &file_shape,
                    keys: &keys,
                    order: &order,
                },
                &Input {
                    shape: &file_shape,
                    keys: &keys,
                    order: &order,
                },
                &output,
                Pairing::Nearest(AsOfBound::After),
                FileScope::Excluding(&excluded),
            )
            .expect("excluded as-of succeeds");
    }
    let calls = PORTS.take().expect("trace started");
    assert_eq!(writer.finish().rows_as_words(), vec![vec![2, 25]]);
    assert_bindings(&left, &calls, &[0, 1]);
    assert_bindings(&right, &calls, &[0, 1]);
}

#[test]
fn as_of_with_excluded_files_and_no_file_key_returns_empty() {
    // Build 139 (finish.rs:3228-3234) returns an empty table when an exclusion list is supplied
    // without any File or Node grouping column on the right input.
    let numeric_shape: Shape = [("key", CellKind::Number), ("order", CellKind::Number)]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec()
        .into();
    let order = ColumnName::from("order".to_owned());
    let n_left = TestTable::from_rows(&numeric_shape, &[&[2, 10]]);
    let n_right = TestTable::from_rows(&numeric_shape, &[&[2, 25]]);
    let n_keys = [ColumnName::from("key".to_owned())];
    let n_output = [OutputColumn {
        name: "next".to_owned().into(),
        side: Side::Right,
        column: order.clone(),
    }];
    let n_out_shape = OutputShape::try_from(SidedOutput {
        inputs: &[&numeric_shape, &numeric_shape],
        output: &n_output,
    })
    .map(Shape::from)
    .expect("valid numeric shape");
    let store = Store::<true>::default();
    let excluded = [CellWord::from(1)];
    let mut n_writer = TestWriter::new(&n_out_shape);
    let bindings = crate::run_factory::paired_columns(Off);
    let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
    {
        let left_reader = store.read(&n_left);
        let right_reader = store.read(&n_right);
        let mut active = pairs::open(&bindings, &left_reader, &right_reader, [], &mut n_writer);
        pairs::ordered_pair(&mut active)
            .pair_rows(
                &Input {
                    shape: &numeric_shape,
                    keys: &n_keys,
                    order: &order,
                },
                &Input {
                    shape: &numeric_shape,
                    keys: &n_keys,
                    order: &order,
                },
                &n_output,
                Pairing::Nearest(AsOfBound::After),
                FileScope::Excluding(&excluded),
            )
            .expect("unscoped excluded as-of returns empty");
    }
    let n_calls = PORTS.take().expect("trace started");
    assert_eq!(n_writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_bindings(&n_left, &n_calls, &[0, 1]);
    assert_bindings(&n_right, &n_calls, &[0, 1]);
}

#[test]
fn bind_projection_checks_each_side_and_reuses_repeated_columns() {
    let shape = |name: &str| {
        Shape::from(vec![ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        }])
    };
    let left_shape = shape("first");
    let right_shape = shape("last");
    let left = TestTable::from_rows(&left_shape, &[&[11]]);
    let right = TestTable::from_rows(&right_shape, &[&[12]]);
    let store = Store::<true>::default();
    let kit = Recorder::default();
    let binding = crate::run_factory::paired_columns(kit.clone());
    let mut writer = TestWriter::new(&crate::test_dispatch::numeric_shape(3));
    let _prior = PriorTrace(PORTS.replace(Some(Vec::new())));
    {
        let lhs = store.read(&left);
        let rhs = store.read(&right);
        let mut active = pairs::open(&binding, &lhs, &rhs, [], &mut writer);
        let mut pair = pairs::ordered_pair(&mut active);
        let first: ColumnName = "first".to_owned().into();
        let last: ColumnName = "last".to_owned().into();
        let column = |side, name: &ColumnName| OutputColumn {
            name: name.clone(),
            side,
            column: name.clone(),
        };
        let mut project = |output: &[OutputColumn]| {
            pair.pair_rows(
                &Input {
                    shape: &left_shape,
                    order: &first,
                    keys: &[],
                },
                &Input {
                    shape: &right_shape,
                    order: &last,
                    keys: &[],
                },
                output,
                Pairing::Nearest(AsOfBound::After),
                FileScope::All,
            )
        };
        for (side, name, input) in [
            (Side::Left, &last, &left_shape),
            (Side::Right, &first, &right_shape),
        ] {
            assert_eq!(
                project(&[column(side, name)]),
                Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: name.clone(),
                    shape: input.clone(),
                })))
            );
        }
        assert_eq!(
            project(&[
                column(Side::Right, &last),
                column(Side::Left, &first),
                column(Side::Right, &last),
            ]),
            Ok(())
        );
    }
    assert_eq!(writer.finish().rows_as_words(), [[12, 11, 12]]);
    let calls = PORTS.take().expect("trace started");
    assert_bindings(&left, &calls, &[0]);
    assert_bindings(&right, &calls, &[0]);
    let snapshot = kit.snapshot().expect("projection spans close");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_groups::service::bind_projection"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 2);
}
