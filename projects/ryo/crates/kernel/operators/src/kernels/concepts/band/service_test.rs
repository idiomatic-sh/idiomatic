//! Verify sorted-band join/semi-join and pushdown exact parity against brute-force evaluation.
#![cfg(test)]
use super::interface::BandServicePort;
use super::schema::{BandHandled, BandRequest, PairPhase};
use crate::compare::concepts::scalar_vm::interface::RegisterMachineServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, PlanExpression, PlanNumber, RowComparison,
    Scalar, SourceAlias, SourceColumns, WholeNumber,
};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort;
use crate::kernels::concepts::band_paths::types::PairContext;
use crate::kernels::concepts::flat_eval::interface::FlatCompilerServicePort;
use crate::kernels::concepts::flat_eval::schema::EmptySymbols;
use crate::kernels::concepts::flat_eval::schema::ScalarProgram;
use crate::kernels::concepts::flat_eval::service_test as flat_tests;
use crate::kernels::concepts::flat_eval::service_test::{CountRuns, Native, Unused};
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort as _;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, SelectArguments};
use crate::prepare::types::PlanInput;
use crate::run::service_test::Calls;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowBuffer;
use ryo_table::table::types::{
    CellKind, CellWord, Count, DirectSlice, KeyReach, MatchedRows, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use std::cell::Cell;

struct FlagOnly<E>(E);
impl<E: RegisterMachineServicePort> RegisterMachineServicePort for FlagOnly<E> {
    fn execute_program(
        &mut self,
        code: &ScalarProgram<'_>,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        let value = self.0.execute_program(code, rows)?;
        if value.0 == CellKind::Flag {
            Ok(value)
        } else {
            Err(OperatorFault::SourceNotText)
        }
    }
}
fn dispatch<'scan, B, P>(binding: &'scan B, paths: P) -> B::Pair<'scan, P>
where
    B: BandBindingServicePort,
    P: BandPathsServicePort + 'scan,
{
    B::Pair::from((binding, paths))
}
fn open_pair<'scan, 'cols, 'read, O, S, E, F, P>(
    owner: &'scan O,
    compiler: &'scan P,
    inputs: &[&'scan S],
    ctx: PairContext<'read, S::Cursor<'cols>>,
    eval: E,
    emit: F,
) -> impl BandServicePort + 'scan
where
    'cols: 'read,
    'read: 'scan,
    O: SelectionWorkerServicePort + ObservationServicePort,
    P: FlatCompilerServicePort<'read>,
    S: TableReadServicePort + 'cols,
    E: RegisterMachineServicePort + 'scan,
    F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
{
    let paths = crate::kernels::concepts::band_path_binding::interface_test::open(
        owner.selection().pair_paths(),
        inputs,
        ctx,
        compiler,
        eval,
        emit,
    );
    dispatch(owner.selection().bands(), paths)
}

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
                    crate::run_factory::empty_tree(),
                    crate::kernel_fixture::symbols(Off),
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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

/// Borrowed non-contiguous column cursor used to verify cross-file zero-`rows_of` execution.
#[derive(Clone, Copy)]
struct TranslatedSliceCol<'a>(&'a [u64]);

impl ColumnReadServicePort for TranslatedSliceCol<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        CellWord::from(self.0[usize::try_from(u32::from(row)).expect("row fits usize")])
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

/// The permitted lookup strategy for each side of a cross-file pair.
#[derive(Clone, Copy)]
enum PieceLookup<'a> {
    Scan,
    All,
    First(&'a Cell<usize>),
}

/// A table whose rows cannot be materialized into a whole-table index.
struct NoRowsOfTable<'a> {
    cols: Vec<&'a [u64]>,
    kinds: Vec<CellKind>,
    rows: usize,
    lookup: PieceLookup<'a>,
}

impl StoredReadServicePort for NoRowsOfTable<'_> {
    fn width(&self) -> Count {
        self.cols.len().into()
    }
    fn rows(&self) -> RowCount {
        self.rows.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        self.kinds[usize::try_from(u32::from(column)).expect("col fits usize")]
    }
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord {
        CellWord::from(
            self.cols[usize::try_from(u32::from(column)).expect("col fits usize")]
                [usize::try_from(u32::from(row)).expect("row fits usize")],
        )
    }
}

impl TableColumnsServicePort for NoRowsOfTable<'_> {
    type Cursor<'a>
        = TranslatedSliceCol<'a>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        TranslatedSliceCol(self.cols[usize::try_from(u32::from(column)).expect("col fits usize")])
    }
}

impl TableReadServicePort for NoRowsOfTable<'_> {
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut RowBuffer) {
        assert!(
            matches!(self.lookup, PieceLookup::All),
            "only exhaustive piece lookups may fill a match buffer"
        );
        into.0.clear();
        let target = u64::from(key);
        let col = self.cols[usize::try_from(u32::from(column)).expect("col fits usize")];
        for (idx, &word) in col.iter().enumerate() {
            if word == target {
                into.0
                    .push(RowNumber::from(u32::try_from(idx).expect("idx fits u32")));
            }
        }
    }
    fn rows_of(&self, _column: ColumnNumber, _key: CellWord) -> MatchedRows<'_> {
        panic!("cross-file FilePieces / asymmetric EveryPiece partner must never call rows_of");
    }
    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_ {
        assert!(
            !matches!(self.lookup, PieceLookup::Scan),
            "asymmetric EveryPiece ScanPartner must not invoke find()"
        );
        let target = u64::from(key);
        let col = self.cols[usize::try_from(u32::from(column)).expect("col fits usize")];
        let mut matches = col
            .iter()
            .enumerate()
            .filter(move |(_, word)| **word == target)
            .map(|(index, _)| RowNumber::from(u32::try_from(index).expect("idx fits u32")));
        let mut polled = false;
        std::iter::from_fn(move || {
            if let PieceLookup::First(calls) = self.lookup {
                assert!(
                    !polled,
                    "first-match lookup must drop the iterator after one poll"
                );
                polled = true;
                calls.set(calls.get() + 1);
            }
            matches.next()
        })
    }
}

/// Runs the pair dispatcher for a single-key equijoin over two `NoRowsOfTable` inputs.
fn run_no_rows_of_join(
    lhs: &NoRowsOfTable<'_>,
    rhs: &NoRowsOfTable<'_>,
    probe: &ProbeMark,
    reaches: [KeyReach; 2],
) -> Vec<(u32, u32)> {
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let select = Selection {
        admission: None,
        candidates: Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
        multiplicity: Multiplicity::All,
        condition: Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
        ),
        values: vec![
            Scalar::Column(0.into(), 1.into(), CellKind::Number),
            Scalar::Column(1.into(), 1.into(), CellKind::Number),
        ],
    };
    let columns = vec![
        SourceColumns(vec![lhs.column(0.into()), lhs.column(1.into())]),
        SourceColumns(vec![rhs.column(0.into()), rhs.column(1.into())]),
    ];
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches,
        empty: EmptySymbols::None,
    };
    let eval = Unused;
    let mut pairs = Vec::new();
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    assert_eq!(
        open_pair(
            &kernels,
            &flat_tests::open_compiler(&flat, &columns),
            &[lhs, rhs],
            ctx,
            eval,
            |pair, _| {
                pairs.push((u32::from(pair[0]), u32::from(pair[1])));
                Ok(())
            }
        )
        .run_pair(BandRequest {
            select: &select,
            probe
        }),
        Ok(BandHandled::Handled)
    );
    pairs
}

#[test]
fn cross_file_asymmetric_everypiece_equijoin_scans_large_partner_without_rows_of() {
    let driver_keys = [42_u64, u64::MAX, 7, 42, 999, 100];
    let driver_tags = [10_u64, 20, 30, 40, 50, 60];
    let mut partner_keys = vec![1_000_000_u64; 5_000];
    let partner_vals: Vec<u64> = (0_u64..5_000).collect();
    partner_keys[50] = 100_u64;
    partner_keys[100] = u64::MAX;
    partner_keys[200] = 42_u64;
    partner_keys[300] = 7_u64;
    partner_keys[400] = 42_u64;
    partner_keys[4_500] = 100_u64;

    let lhs = NoRowsOfTable {
        cols: vec![&driver_keys, &driver_tags],
        kinds: vec![CellKind::Number, CellKind::Number],
        rows: driver_keys.len(),
        lookup: PieceLookup::Scan,
    };
    let rhs = NoRowsOfTable {
        cols: vec![&partner_keys, &partner_vals],
        kinds: vec![CellKind::Number, CellKind::Number],
        rows: partner_keys.len(),
        lookup: PieceLookup::Scan,
    };
    let rhs_pieces = NoRowsOfTable {
        cols: vec![&partner_keys, &partner_vals],
        kinds: vec![CellKind::Number, CellKind::Number],
        rows: partner_keys.len(),
        lookup: PieceLookup::All,
    };

    let want_exhaustive = vec![
        (0, 200),
        (0, 400),
        (2, 300),
        (3, 200),
        (3, 400),
        (5, 50),
        (5, 4_500),
    ];
    let want_semi = vec![(0, 200), (2, 300), (3, 200), (5, 50)];

    assert_eq!(
        run_no_rows_of_join(
            &lhs,
            &rhs,
            &ProbeMark::Unmarked,
            [KeyReach::EveryPiece, KeyReach::EveryPiece],
        ),
        want_exhaustive
    );
    assert_eq!(
        run_no_rows_of_join(
            &lhs,
            &rhs,
            &ProbeMark::Probed(1.into()),
            [KeyReach::EveryPiece, KeyReach::EveryPiece],
        ),
        want_semi
    );
    assert_eq!(
        run_no_rows_of_join(
            &lhs,
            &rhs_pieces,
            &ProbeMark::Unmarked,
            [KeyReach::EveryPiece, KeyReach::FilePieces],
        ),
        want_exhaustive
    );
    let calls = Cell::new(0);
    let first_only = NoRowsOfTable {
        lookup: PieceLookup::First(&calls),
        ..rhs_pieces
    };
    assert_eq!(
        run_no_rows_of_join(
            &lhs,
            &first_only,
            &ProbeMark::Probed(1.into()),
            [KeyReach::EveryPiece, KeyReach::FilePieces],
        ),
        want_semi
    );
    // Five non-null keys, including one miss and two probes of 42.
    assert_eq!(calls.get(), 5);
    calls.set(0);
    assert_eq!(
        run_no_rows_of_join(
            &first_only,
            &lhs,
            &ProbeMark::Probed(0.into()),
            [KeyReach::FilePieces, KeyReach::EveryPiece],
        ),
        [(200, 0), (300, 2), (200, 3), (50, 5)]
    );
    assert_eq!(calls.get(), 5);
}

#[test]
fn run_pair_keeps_fallback_distinct_from_invalid_sources_and_callback_errors() {
    let kit = Recorder::default();
    let flat = crate::kernels::concepts::flat_eval::factory::new(kit.clone());
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let shape = schema(&[("n", CellKind::Number)]);
    let table = TestTable::from_rows(&shape, &[&[3]]);
    let readers = [table.reader(), table.reader()];
    let columns = readers
        .each_ref()
        .map(|reader| SourceColumns(vec![reader.column(0.into())]));
    let run = |count, condition| {
        let select = Selection {
            admission: None,
            candidates: Candidates::All,
            multiplicity: Multiplicity::All,
            condition,
            values: Vec::new(),
        };
        let ctx = PairContext {
            columns: &columns,
            bucketed: [None, None],
            phase: PairPhase::CrossFile,
            reaches: [KeyReach::EveryPiece; 2],
            empty: EmptySymbols::None,
        };
        let pair = &readers.each_ref()[..count];
        open_pair(
            &kernels,
            &flat_tests::open_compiler(&flat, &columns),
            pair,
            ctx,
            FlagOnly(Native(&columns)),
            |_, _| Err(OperatorFault::NotRun),
        )
        .run_pair(BandRequest {
            select: &select,
            probe: &ProbeMark::Unmarked,
        })
    };
    let constant = Scalar::Value(CellKind::Flag, 1_u64.into());
    assert_eq!(
        run(1, Scalar::Value(CellKind::Number, 0_u64.into())),
        Ok(BandHandled::Fallback)
    );
    assert_eq!(
        run(2, Scalar::Column(64.into(), 0.into(), CellKind::Number)),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        run(2, Scalar::Value(CellKind::Number, 0_u64.into())),
        Err(OperatorFault::SourceNotText)
    );
    assert_eq!(run(2, constant), Err(OperatorFault::NotRun));
    let snapshot = kit.snapshot().expect("all pair calls closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::band::service::run_pair"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 3);
}

/// A sink fault must leave the band ready to run the same request again.
fn check_retry(worker: &mut impl BandServicePort) {
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: Vec::new(),
    };
    assert_eq!(
        worker.run_pair(BandRequest {
            select: &select,
            probe: &ProbeMark::Unmarked
        }),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        worker.run_pair(BandRequest {
            select: &select,
            probe: &ProbeMark::Unmarked
        }),
        Ok(BandHandled::Handled)
    );
}

#[test]
fn retry_uses_the_same_bound_evaluator_and_sink_and_keeps_the_recording_balanced() {
    let kit = Recorder::default();
    let flat = crate::kernels::concepts::flat_eval::factory::new(kit.clone());
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let shape = schema(&[("n", CellKind::Number)]);
    let left = TestTable::from_rows(&shape, &[&[8]]);
    let right = TestTable::from_rows(&shape, &[&[9], &[10]]);
    let readers = [left.reader(), right.reader()];
    let columns = readers
        .each_ref()
        .map(|reader| SourceColumns(vec![reader.column(0.into())]));
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
        empty: EmptySymbols::None,
    };
    let evaluated = Cell::new(0_usize);
    let mut observed = Vec::new();
    {
        let compiler = flat_tests::open_compiler(&flat, &columns);
        let mut worker = open_pair(
            &kernels,
            &compiler,
            &readers.each_ref(),
            ctx,
            CountRuns(&evaluated, Native(&columns)),
            |pair, _| {
                observed.push(pair.map(u32::from));
                if observed.len() == 1 {
                    Err(OperatorFault::NotRun)
                } else {
                    Ok(())
                }
            },
        );
        check_retry(&mut worker);
    }
    assert_eq!(observed, [[0, 0], [0, 0], [0, 1]]);
    assert_eq!(evaluated.get(), 2);
    let snapshot = kit.snapshot().expect("both calls closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::band::service::run_pair"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

fn check(binding: &impl BandBindingServicePort<Kit = Recorder>, paths: impl BandPathsServicePort) {
    const RUN_PAIR: &str = "ryo_operators::kernels::concepts::band::service::run_pair";
    assert!(
        binding
            .observer()
            .snapshot()
            .expect("unused observer")
            .threads
            .is_empty()
    );
    assert_eq!(binding.observer(), &Calls(RUN_PAIR, 0));
    check_retry(&mut dispatch(binding, paths));
    assert_eq!(binding.observer(), &Calls(RUN_PAIR, 2));
    let snapshot = binding.observer().snapshot().expect("both calls closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::band::service::run_pair"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

#[test]
fn factory_retries_the_failed_row_before_advancing() {
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let shape = schema(&[("n", CellKind::Number)]);
    let left = TestTable::from_rows(&shape, &[&[5], &[6]]);
    let right = TestTable::from_rows(&shape, &[&[9]]);
    let readers = [left.reader(), right.reader()];
    let columns = readers
        .each_ref()
        .map(|reader| SourceColumns(vec![reader.column(0.into())]));
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
        empty: EmptySymbols::None,
    };
    let mut observed = Vec::new();
    check(
        &super::factory::new(Recorder::default()),
        crate::kernels::concepts::band_path_binding::interface_test::open(
            &crate::kernels::concepts::band_paths::factory::new(Off),
            &readers.each_ref(),
            ctx,
            &flat_tests::open_compiler(&flat, ctx.columns),
            Native(&columns),
            |pair, _| {
                observed.push(pair.map(u32::from));
                if observed.len() == 1 {
                    Err(OperatorFault::NotRun)
                } else {
                    Ok(())
                }
            },
        ),
    );
    assert_eq!(observed, [[0, 0], [0, 0], [1, 0]]);
}
