//! Verify the historical partition hash and physical-column ordering.
use super::schema::Key;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedPairing as _;
use crate::test_tables::{PortCall, TestTable};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::{CellKind, CellWord, ColumnNumber, Shape, ShapeColumn};
use std::hash::{BuildHasher as _, BuildHasherDefault};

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
    let hasher = BuildHasherDefault::<rustc_hash::FxHasher>::default();
    for width in 0..=12 {
        let columns = (0..width).rev().map(ColumnNumber::from).collect::<Vec<_>>();
        let stored = words
            .iter()
            .take(columns.len())
            .rev()
            .copied()
            .map(CellWord::from)
            .collect::<Vec<_>>();
        let historical = ryo_table::row_key::service::from_cells(&stored);
        assert_eq!(
            hasher.hash_one(&historical),
            hasher.hash_one(Key {
                columns: &crate::operator_catalog::concepts::columns::service::cursors(
                    &reader, &columns
                ),
                row: 0.into()
            })
        );
    }
}

#[test]
fn composite_matches_and_as_of_bind_each_key_once_per_input() {
    use crate::operator_catalog::collections::operators::ordered_match::types::Input;
    use crate::operator_catalog::collections::operators::ordered_match::types::Pairing;
    use crate::test_tables::{PORTS, Store, TestWriter};
    use crate::{AsOfBound, OutputColumn, Side};
    use ryo_table::{TableWrite as _, Tables as _};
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
    let order: ryo_table::ColumnName = "order".to_owned().into();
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
    let output_shape =
        crate::operator_catalog::concepts::columns::service::sided(&[&shape, &shape], &output)
            .expect("valid projection");
    let dictionary = ryo_symbols::factory::new(instrumentation::Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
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
            let _old = PORTS.replace(Some(Vec::new()));
            crate::test_worker::kernels(
                ryo_symbols::factory::new(instrumentation::Off),
                instrumentation::Off,
            )
            .pair_rows(
                &Input {
                    rows: &store.read(&left),
                    shape: &shape,
                    keys: &keys,
                    order: &order,
                },
                &Input {
                    rows: &store.read(&right),
                    shape: &shape,
                    keys: &keys,
                    order: &order,
                },
                &output,
                pairing,
                None,
                &mut writer,
            )
            .expect("paired every group");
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
    use crate::operator_catalog::collections::operators::ordered_match::types::Input;
    use crate::operator_catalog::collections::operators::ordered_match::types::Pairing;
    use crate::test_tables::{PORTS, Store, TestWriter};
    use crate::{OutputColumn, Side};
    use ryo_symbols::intern::interface::InternServicePort as _;
    use ryo_table::{TableWrite as _, Tables as _};
    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);

    let mut dictionary = ryo_symbols::factory::new(instrumentation::Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let alpha = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"alpha".as_slice().into()),
    ));
    let beta = u64::from(u32::from(
        fixture_words.intern(&mut dictionary, b"beta".as_slice().into()),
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
    let order: ryo_table::ColumnName = "order".to_owned().into();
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
            .collect::<Vec<ryo_table::ColumnName>>();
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
        let output_shape =
            crate::operator_catalog::concepts::columns::service::sided(&[&shape, &shape], &output)
                .expect("valid projection");
        let mut writer = TestWriter::new(&output_shape);
        let _old = PORTS.replace(Some(Vec::new()));
        crate::test_worker::kernels(
            ryo_symbols::factory::new(instrumentation::Off),
            instrumentation::Off,
        )
        .pair_rows(
            &Input {
                rows: &store.read(&left),
                shape: &shape,
                keys: &keys,
                order: &order,
            },
            &Input {
                rows: &store.read(&right),
                shape: &shape,
                keys: &keys,
                order: &order,
            },
            &output,
            Pairing::Consume(&dictionary),
            None,
            &mut writer,
        )
        .expect("specialized match succeeds");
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
    let address = std::sync::Arc::as_ptr(table.as_ref()).addr();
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
    use crate::operator_catalog::collections::operators::ordered_match::types::Input;
    use crate::operator_catalog::collections::operators::ordered_match::types::Pairing;
    use crate::test_tables::{PORTS, Store, TestWriter};
    use crate::{AsOfBound, OutputColumn, Side};
    use ryo_table::{TableWrite as _, Tables as _};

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
    let keys = [ryo_table::ColumnName::from("file".to_owned())];
    let order = ryo_table::ColumnName::from("order".to_owned());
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
    let output_shape = crate::operator_catalog::concepts::columns::service::sided(
        &[&file_shape, &file_shape],
        &output,
    )
    .expect("valid shape");
    let store = Store::<true>::default();
    let excluded = [CellWord::from(1)];
    let mut writer = TestWriter::new(&output_shape);
    let _old = PORTS.replace(Some(Vec::new()));
    crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .pair_rows(
        &Input {
            rows: &store.read(&left),
            shape: &file_shape,
            keys: &keys,
            order: &order,
        },
        &Input {
            rows: &store.read(&right),
            shape: &file_shape,
            keys: &keys,
            order: &order,
        },
        &output,
        Pairing::Nearest(AsOfBound::After),
        Some(&excluded),
        &mut writer,
    )
    .expect("excluded as-of succeeds");
    let calls = PORTS.take().expect("trace started");
    assert_eq!(writer.finish().rows_as_words(), vec![vec![2, 25]]);
    assert_bindings(&left, &calls, &[0, 1]);
    assert_bindings(&right, &calls, &[0, 1]);
}

#[test]
fn as_of_with_excluded_files_and_no_file_key_returns_empty() {
    use crate::operator_catalog::collections::operators::ordered_match::types::Input;
    use crate::operator_catalog::collections::operators::ordered_match::types::Pairing;
    use crate::test_tables::{PORTS, Store, TestWriter};
    use crate::{AsOfBound, OutputColumn, Side};
    use ryo_table::{TableWrite as _, Tables as _};

    // Build 139 (finish.rs:3228-3234) returns an empty table when an exclusion list is supplied
    // without any File or Node grouping column on the right input.
    let numeric_shape: Shape = [("key", CellKind::Number), ("order", CellKind::Number)]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec()
        .into();
    let order = ryo_table::ColumnName::from("order".to_owned());
    let n_left = TestTable::from_rows(&numeric_shape, &[&[2, 10]]);
    let n_right = TestTable::from_rows(&numeric_shape, &[&[2, 25]]);
    let n_keys = [ryo_table::ColumnName::from("key".to_owned())];
    let n_output = [OutputColumn {
        name: "next".to_owned().into(),
        side: Side::Right,
        column: order.clone(),
    }];
    let n_out_shape = crate::operator_catalog::concepts::columns::service::sided(
        &[&numeric_shape, &numeric_shape],
        &n_output,
    )
    .expect("valid numeric shape");
    let store = Store::<true>::default();
    let excluded = [CellWord::from(1)];
    let mut n_writer = TestWriter::new(&n_out_shape);
    let _old = PORTS.replace(Some(Vec::new()));
    crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    )
    .pair_rows(
        &Input {
            rows: &store.read(&n_left),
            shape: &numeric_shape,
            keys: &n_keys,
            order: &order,
        },
        &Input {
            rows: &store.read(&n_right),
            shape: &numeric_shape,
            keys: &n_keys,
            order: &order,
        },
        &n_output,
        Pairing::Nearest(AsOfBound::After),
        Some(&excluded),
        &mut n_writer,
    )
    .expect("unscoped excluded as-of returns empty");
    let n_calls = PORTS.take().expect("trace started");
    assert_eq!(n_writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_bindings(&n_left, &n_calls, &[0, 1]);
    assert_bindings(&n_right, &n_calls, &[0, 1]);
}
