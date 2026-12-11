//! Observe the operation through its real file-worker and store ports.

#[test]
fn physical_probe() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe/item_test.rs";
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let point = "operators.kernel.antijoin.probe";

    crate::cases::check(
        source,
        "an_antijoin_runs_it",
        &true,
        &(crate::test_dispatch::entered_kernel(
            &anti,
            &[(&shape, &[&[3], &[7]]), (&shape, &[&[7]])],
            &[&[3]],
            point,
        )?),
    );
    crate::cases::check(
        source,
        "a_union_does_not_run_it",
        &false,
        &(crate::test_dispatch::union_entered(point)?),
    );
    Ok(())
}

#[test]
fn physical_probe_right() -> Result<(), crate::OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/probe_right/item_test.rs";
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let shape = crate::test_dispatch::numeric_shape(1);
    let union = crate::OperatorCall::Union(crate::UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    for (label, call, expected, expected_index) in [
        ("an_antijoin_runs_it", anti, vec![vec![3]], true),
        (
            "a_union_does_not_run_it",
            union,
            vec![vec![3], vec![7]],
            false,
        ),
    ] {
        let left = crate::test_tables::TestTable::from_rows(&shape, &[&[3], &[7]]);
        let right = crate::test_tables::TestTable::from_rows(&shape, &[&[7]]);
        let mut work = crate::test_worker::restore(
            &call,
            [
                crate::PlanInput::Relation(0.into()),
                crate::PlanInput::Relation(1.into()),
            ],
            &[shape.clone(), shape.clone()],
            vec![left.clone(), right.clone()],
            instrumentation::Off,
        )?;
        assert_eq!(crate::test_streams::output(&mut work, 0)?, expected);
        let cached = |table: &crate::test_tables::TestTable| {
            table
                .reader()
                .postings()
                .iter()
                .any(|slot| slot.get().is_some())
        };
        crate::cases::check(
            source,
            label,
            &(false, expected_index),
            &(cached(&left), cached(&right)),
        );
    }
    Ok(())
}

#[test]
fn composite_multi_key_skewed_first_column_is_exact_and_linear() -> Result<(), crate::OperatorFault>
{
    let shape = crate::test_dispatch::numeric_shape(3);
    let anti = crate::OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![
            "0".to_owned().into(),
            "1".to_owned().into(),
            "2".to_owned().into(),
        ],
        right_on: vec![
            "0".to_owned().into(),
            "1".to_owned().into(),
            "2".to_owned().into(),
        ],
    });
    // Left-indexed path (|L| < |R|) with duplicate left keys and all rows sharing col 0 = 1.
    let mut left_rows: Vec<[u64; 3]> = Vec::new();
    for i in 0_u64..1_000_u64 {
        left_rows.push([1_u64, i, i + 1_u64]);
        if i % 250_u64 == 0_u64 {
            left_rows.push([1_u64, i, i + 1_u64]);
        }
    }
    let mut right_rows: Vec<[u64; 3]> = Vec::new();
    for i in 0_u64..1_000_u64 {
        if i % 100_u64 != 0_u64 {
            right_rows.push([1_u64, i, i + 1_u64]);
        }
    }
    // Pad right with extra skewed entries so |R| > |L| decisively.
    for i in 1_000_u64..4_000_u64 {
        right_rows.push([1_u64, i, i + 1_u64]);
    }
    let left_refs: Vec<&[u64]> = left_rows.iter().map(<[u64; 3]>::as_slice).collect();
    let right_refs: Vec<&[u64]> = right_rows.iter().map(<[u64; 3]>::as_slice).collect();
    let left = crate::test_tables::TestTable::from_rows(&shape, &left_refs);
    let right = crate::test_tables::TestTable::from_rows(&shape, &right_refs);
    let mut work = crate::test_worker::restore(
        &anti,
        [
            crate::PlanInput::Relation(0.into()),
            crate::PlanInput::Relation(1.into()),
        ],
        &[shape.clone(), shape.clone()],
        vec![left, right],
        instrumentation::Off,
    )?;
    let expected_left_indexed: Vec<Vec<u64>> = left_rows
        .iter()
        .filter(|row| row[1] % 100_u64 == 0_u64)
        .map(|row| row.to_vec())
        .collect();
    assert_eq!(
        crate::test_streams::output(&mut work, 0)?,
        expected_left_indexed
    );

    // Right-indexed path (|R| <= |L|) with all rows sharing col 0 = 1.
    let small_right_rows: Vec<[u64; 3]> = (0_u64..500_u64)
        .map(|i| [1_u64, i * 2_u64, i * 2_u64 + 1_u64])
        .collect();
    let small_right_refs: Vec<&[u64]> = small_right_rows.iter().map(<[u64; 3]>::as_slice).collect();
    let left_big = crate::test_tables::TestTable::from_rows(&shape, &left_refs);
    let right_small = crate::test_tables::TestTable::from_rows(&shape, &small_right_refs);
    let mut work_small = crate::test_worker::restore(
        &anti,
        [
            crate::PlanInput::Relation(0.into()),
            crate::PlanInput::Relation(1.into()),
        ],
        &[shape.clone(), shape],
        vec![left_big, right_small],
        instrumentation::Off,
    )?;
    let expected_right_indexed: Vec<Vec<u64>> = left_rows
        .iter()
        .filter(|row| row[1] % 2_u64 == 1_u64)
        .map(|row| row.to_vec())
        .collect();
    assert_eq!(
        crate::test_streams::output(&mut work_small, 0)?,
        expected_right_indexed
    );
    Ok(())
}

#[test]
fn mismatched_cell_kind_key_pair_is_not_dropped_under_single_file_clean()
-> Result<(), crate::OperatorFault> {
    use ryo_table::{CellKind, Shape, ShapeColumn, TableWrite as _, Tables as _};
    let left_shape = Shape::from(vec![
        ShapeColumn {
            name: "node".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "tag".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let right_shape = Shape::from(vec![
        ShapeColumn {
            name: "node".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "tag".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let args = crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["node".to_owned().into(), "tag".to_owned().into()],
        right_on: vec!["node".to_owned().into(), "tag".to_owned().into()],
    };
    let left = crate::test_tables::TestTable::from_rows(&left_shape, &[&[1_u64, 10_u64]]);
    let right = crate::test_tables::TestTable::from_rows(&right_shape, &[&[1_u64, 20_u64]]);
    let mut store = crate::test_tables::Store::<false>::default();
    let prepared = store.prepare(&left_shape);
    let mut writer = store.write(&prepared, 1.into());
    super::item::run_with_elision(
        &args,
        &left.reader(),
        &right.reader(),
        &left_shape,
        &right_shape,
        crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean,
        &mut writer,
    )?;
    let out = writer.finish();
    assert_eq!(
        out.rows_as_words(),
        vec![vec![1_u64, 10_u64]],
        "mismatched CellKind pair must NOT be dropped as CellKind::File under SingleFileClean"
    );
    Ok(())
}
