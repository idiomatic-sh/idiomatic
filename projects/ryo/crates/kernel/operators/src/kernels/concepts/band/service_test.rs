//! Verify sorted-band join/semi-join and pushdown exact parity against brute-force evaluation.
#![cfg(test)]
use super::service::classify_band;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, PlanExpression, PlanNumber, RowComparison,
    SourceAlias, WholeNumber,
};
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::concepts::arguments::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::PlanInput;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};

fn col(alias: &str, name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(alias.to_owned().into()),
        column: name.to_owned().into(),
    })
}

fn cmp(op: Comparator, left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn and(left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::And(ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn num(value: i64) -> PlanExpression {
    PlanExpression::Number(PlanNumber::Whole(WholeNumber::from(value)))
}

fn schema(cols: &[(&str, CellKind)]) -> Shape {
    cols.iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

/// Independent brute-force oracle for a two-source range select with equality + bounds + filter.
fn oracle_band(
    lhs: &[Vec<u64>],
    rhs: &[Vec<u64>],
    op_lo: Comparator,
    op_hi: Comparator,
    stop_on_first: bool,
    project_probed: bool,
) -> Vec<Vec<u64>> {
    let check_ord = |op: Comparator, left: i64, right: i64| match op {
        Comparator::Less => left < right,
        Comparator::LessOrEqual => left <= right,
        Comparator::Greater => left > right,
        Comparator::GreaterOrEqual => left >= right,
        Comparator::Equal => left == right,
        Comparator::NotEqual => left != right,
    };
    let mut expected = Vec::new();
    for lhs_row in lhs {
        let (l_key, l_lo, l_hi, l_tag) = (lhs_row[0], lhs_row[1], lhs_row[2], lhs_row[3]);
        if l_key == u64::MAX || l_lo == u64::MAX || l_hi == u64::MAX || l_tag.cast_signed() <= 0 {
            continue;
        }
        for rhs_row in rhs {
            let (r_key, r_pos, r_tag) = (rhs_row[0], rhs_row[1], rhs_row[2]);
            if r_key == u64::MAX || r_pos == u64::MAX || r_tag.cast_signed() <= 0 {
                continue;
            }
            if r_key == l_key
                && check_ord(op_lo, r_pos.cast_signed(), l_lo.cast_signed())
                && check_ord(op_hi, r_pos.cast_signed(), l_hi.cast_signed())
            {
                if project_probed {
                    expected.push(vec![l_key, l_lo, l_hi, r_pos, r_tag]);
                } else {
                    expected.push(vec![l_key, l_lo, l_hi]);
                }
                if stop_on_first {
                    break;
                }
            }
        }
    }
    expected
}

fn band_call(
    op_lo: Comparator,
    op_hi: Comparator,
    probe: ProbeMark,
    project_probed: bool,
) -> OperatorCall {
    let condition = and(
        and(
            cmp(Comparator::Equal, col("a", "grp"), col("b", "grp")),
            and(
                cmp(op_lo, col("b", "pos"), col("a", "lo")),
                cmp(op_hi, col("b", "pos"), col("a", "hi")),
            ),
        ),
        and(
            cmp(Comparator::Greater, col("a", "tag"), num(0)),
            cmp(Comparator::Greater, col("b", "tag"), num(0)),
        ),
    );
    let mut items = vec![
        SelectItem {
            name: "grp".to_owned().into(),
            value: col("a", "grp"),
        },
        SelectItem {
            name: "lo".to_owned().into(),
            value: col("a", "lo"),
        },
        SelectItem {
            name: "hi".to_owned().into(),
            value: col("a", "hi"),
        },
    ];
    if project_probed {
        items.push(SelectItem {
            name: "pos".to_owned().into(),
            value: col("b", "pos"),
        });
        items.push(SelectItem {
            name: "rtag".to_owned().into(),
            value: col("b", "tag"),
        });
    }
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("a".to_owned().into()),
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Written("b".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(items.into()),
        condition: RowCondition::Tested(condition.into()),
        probe,
        count: CountMark::Unmarked,
    })
}

#[test]
fn sorted_band_matches_oracle_across_comparators_extremes_and_probe_modes() {
    let lhs_shape = schema(&[
        ("grp", CellKind::Node),
        ("lo", CellKind::Number),
        ("hi", CellKind::Number),
        ("tag", CellKind::Number),
    ]);
    let rhs_shape = schema(&[
        ("grp", CellKind::Node),
        ("pos", CellKind::Number),
        ("tag", CellKind::Number),
    ]);
    let lhs_rows: Vec<Vec<u64>> = vec![
        vec![1, 10_i64.cast_unsigned(), 20_i64.cast_unsigned(), 1],
        vec![1, (-5_i64).cast_unsigned(), 5_i64.cast_unsigned(), 1],
        vec![1, 10_i64.cast_unsigned(), 20_i64.cast_unsigned(), 0],
        vec![1, i64::MAX.cast_unsigned(), i64::MAX.cast_unsigned(), 1],
        vec![1, i64::MIN.cast_unsigned(), i64::MIN.cast_unsigned(), 1],
        vec![2, 0, 100, 1],
        vec![3, u64::MAX, 10, 1],
    ];
    let rhs_rows: Vec<Vec<u64>> = vec![
        vec![1, 20_i64.cast_unsigned(), 5],
        vec![1, 10_i64.cast_unsigned(), 2],
        vec![1, 15_i64.cast_unsigned(), 3],
        vec![1, 15_i64.cast_unsigned(), 0],
        vec![1, (-5_i64).cast_unsigned(), 7],
        vec![1, i64::MAX.cast_unsigned(), 9],
        vec![1, i64::MIN.cast_unsigned(), 11],
        vec![1, u64::MAX, 13],
        vec![2, 50, 1],
    ];
    let lhs_table = TestTable::from_rows(
        &lhs_shape,
        &lhs_rows.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    );
    let rhs_table = TestTable::from_rows(
        &rhs_shape,
        &rhs_rows.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    );

    for (op_lo, op_hi) in [
        (Comparator::GreaterOrEqual, Comparator::LessOrEqual),
        (Comparator::Greater, Comparator::Less),
        (Comparator::GreaterOrEqual, Comparator::Less),
        (Comparator::Greater, Comparator::LessOrEqual),
    ] {
        for (probe, stop_on_first) in [
            (ProbeMark::Probed(1.into()), true),
            (ProbeMark::Unmarked, false),
        ] {
            for project_probed in [false, true] {
                let call = band_call(op_lo, op_hi, probe.clone(), project_probed);
                let mut work = test_worker::restore(
                    &call,
                    [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
                    &[lhs_shape.clone(), rhs_shape.clone()],
                    vec![lhs_table.clone(), rhs_table.clone()],
                    Off,
                )
                .expect("band select binds");
                let actual = match test_worker::execute(&mut work).expect("band select runs") {
                    NodeTable::Materialized(table) => table.rows_as_words(),
                    NodeTable::Empty => Vec::new(),
                    NodeTable::Absent => panic!("absent band output"),
                };
                let expected = oracle_band(
                    &lhs_rows,
                    &rhs_rows,
                    op_lo,
                    op_hi,
                    stop_on_first,
                    project_probed,
                );
                assert_eq!(
                    actual, expected,
                    "mismatch for op_lo={op_lo:?} op_hi={op_hi:?} probe={probe:?} project_probed={project_probed}"
                );
            }
        }
    }
}

#[test]
fn classify_band_extracts_equality_keys_and_inequality_bounds() {
    use crate::compare::types::Scalar;
    let cond = Scalar::And(
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::File)),
            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::File)),
        )),
        Box::new(Scalar::And(
            Box::new(Scalar::Compare(
                Comparator::LessOrEqual,
                Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Number)),
                Box::new(Scalar::Column(1.into(), 1.into(), CellKind::Number)),
            )),
            Box::new(Scalar::Compare(
                Comparator::GreaterOrEqual,
                Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
                Box::new(Scalar::Column(1.into(), 1.into(), CellKind::Number)),
            )),
        )),
    );
    let shape = classify_band(&cond, super::schema::BandSide::Right).expect("band recognized");
    assert_eq!(shape.eqs.len(), 1);
    assert_eq!(shape.band_col, 1.into());
    assert_eq!(shape.bounds.len(), 2);
    assert_eq!(shape.rest.len(), 0);
}

#[test]
fn equijoin_reuses_selective_partner_prefilter_and_composite_keys_with_exact_parity() {
    let lhs_shape = schema(&[
        ("k1", CellKind::Number),
        ("k2", CellKind::Number),
        ("ltag", CellKind::Number),
    ]);
    let rhs_shape = schema(&[
        ("k1", CellKind::Number),
        ("k2", CellKind::Number),
        ("rtag", CellKind::Number),
    ]);
    let lhs_rows: Vec<Vec<u64>> = (0..12_u64).map(|i| vec![i % 3, i % 2, i % 4]).collect();
    let rhs_rows: Vec<Vec<u64>> = (0..20_u64)
        .map(|j| vec![j % 3, j % 2, if j % 5 == 0 { 99 } else { j % 7 }])
        .collect();
    let lhs_table = TestTable::from_rows(
        &lhs_shape,
        &lhs_rows.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    );
    let rhs_table = TestTable::from_rows(
        &rhs_shape,
        &rhs_rows.iter().map(Vec::as_slice).collect::<Vec<_>>(),
    );

    let condition = and(
        and(
            cmp(Comparator::Equal, col("a", "k1"), col("b", "k1")),
            cmp(Comparator::Equal, col("a", "k2"), col("b", "k2")),
        ),
        and(
            cmp(Comparator::Equal, col("a", "ltag"), num(1)),
            cmp(Comparator::Equal, col("b", "rtag"), num(99)),
        ),
    );
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("a".to_owned().into()),
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Written("b".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: "k1".to_owned().into(),
                    value: col("a", "k1"),
                },
                SelectItem {
                    name: "k2".to_owned().into(),
                    value: col("a", "k2"),
                },
                SelectItem {
                    name: "rtag".to_owned().into(),
                    value: col("b", "rtag"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut work = test_worker::restore(
        &call,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[lhs_shape, rhs_shape],
        vec![lhs_table, rhs_table],
        Off,
    )
    .expect("selective composite equijoin binds");
    let actual = match test_worker::execute(&mut work).expect("runs") {
        NodeTable::Materialized(table) => table.rows_as_words(),
        NodeTable::Empty => Vec::new(),
        NodeTable::Absent => panic!("absent output"),
    };
    let mut expected = Vec::new();
    for lhs_row in &lhs_rows {
        if lhs_row[2] != 1 {
            continue;
        }
        for rhs_row in &rhs_rows {
            if rhs_row[2] == 99 && lhs_row[0] == rhs_row[0] && lhs_row[1] == rhs_row[1] {
                expected.push(vec![lhs_row[0], lhs_row[1], rhs_row[2]]);
            }
        }
    }
    assert_eq!(actual, expected);
}

#[test]
fn single_file_equijoin_skips_file_postings_index() {
    let file_shape = schema(&[("file", CellKind::File), ("val", CellKind::Number)]);
    let file_lhs = TestTable::from_rows(&file_shape, &[&[0, 1], &[0, 2]]);
    let file_rhs = TestTable::from_rows(&file_shape, &[&[0, 2], &[0, 3]]);
    let file_cond = and(
        cmp(Comparator::Equal, col("a", "file"), col("b", "file")),
        cmp(Comparator::Less, col("a", "val"), col("b", "val")),
    );
    let file_call = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("a".to_owned().into()),
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Written("b".to_owned().into()),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: "lv".to_owned().into(),
                    value: col("a", "val"),
                },
                SelectItem {
                    name: "rv".to_owned().into(),
                    value: col("b", "val"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(file_cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut file_work = test_worker::restore(
        &file_call,
        [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        &[file_shape.clone(), file_shape],
        vec![file_lhs, file_rhs.clone()],
        Off,
    )
    .expect("file-only join binds");
    let file_actual = match test_worker::execute(&mut file_work).expect("file-only join runs") {
        NodeTable::Materialized(table) => table.rows_as_words(),
        NodeTable::Empty => Vec::new(),
        NodeTable::Absent => panic!("absent file-only output"),
    };
    assert_eq!(file_actual, vec![vec![1, 2], vec![1, 3], vec![2, 3]]);
    assert!(
        file_rhs.reader().postings()[0].get().is_none(),
        "single-file join must not build a postings index on CellKind::File"
    );
}
