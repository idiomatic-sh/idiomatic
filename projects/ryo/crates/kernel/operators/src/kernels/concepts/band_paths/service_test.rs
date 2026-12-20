//! The `band_paths` service's behavior through its contract.

use super::interface::BandPathsServicePort;
use super::service;
use super::types::PairContext;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Scalar, SourceColumns};
use crate::kernels::concepts::band::schema::BandSide;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::band_path_binding::interface_test as binding;
use crate::kernels::concepts::flat_eval::schema::EmptySymbols;
use crate::kernels::concepts::flat_eval::service_test as flat_tests;

use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::Calls;
use crate::test_tables::TestTable;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::{KeyReach, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::cell::Cell;

#[test]
fn classify_band_extracts_equality_keys_and_inequality_bounds() {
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
    let shape = service::classify_band(&cond, BandSide::Right).expect("band recognized");
    assert_eq!(shape.eqs.len(), 1);
    assert_eq!(shape.band_col, 1.into());
    assert_eq!(shape.bounds.len(), 2);
    assert_eq!(shape.rest.len(), 0);
}

fn check_paths(paths: &mut impl BandPathsServicePort) {
    let mut select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: Vec::new(),
    };
    let request = BandRequest {
        select: &select,
        probe: &ProbeMark::Unmarked,
    };
    assert_eq!(paths.sorted(request), Ok(BandHandled::Fallback));
    assert_eq!(paths.pushed(request), Err(OperatorFault::NotRun));
    assert_eq!(paths.pushed(request), Ok(BandHandled::Handled));
    select.condition = Scalar::Compare(
        Comparator::Less,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
    );
    let ordered = BandRequest {
        select: &select,
        probe: &ProbeMark::Probed(1.into()),
    };
    assert_eq!(paths.sorted(ordered), Err(OperatorFault::NotRun));
    assert_eq!(paths.sorted(ordered), Ok(BandHandled::Handled));
}

#[test]
fn both_paths_retry_the_first_failed_publication_and_preserve_pair_order() {
    let events = Recorder::default();
    check(&super::factory::new(events.clone()));
    assert_eq!(events, Calls(SORTED, 3));
    assert_eq!(events, Calls(PUSHED, 2));
}

const SORTED: &str = "ryo_operators::kernels::concepts::band_paths::service::sorted";
const PUSHED: &str = "ryo_operators::kernels::concepts::band_paths::service::pushed";

fn check(policy: &impl BandPathBindingServicePort<Kit = Recorder>) {
    assert_eq!(policy.observer(), &Calls(SORTED, 0));
    assert_eq!(policy.observer(), &Calls(PUSHED, 0));
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let shape: Shape = vec![ShapeColumn {
        name: "n".to_owned().into(),
        kind: CellKind::Number,
    }]
    .into();
    let left = TestTable::from_rows(&shape, &[&[5], &[9]]);
    let right = TestTable::from_rows(&shape, &[&[8], &[4]]);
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
    let mut emitted = Vec::new();
    check_paths(&mut binding::open(
        policy,
        &readers.each_ref(),
        ctx,
        &flat_tests::open_compiler(&flat, &columns),
        |expr, rows| {
            if let Scalar::Value(CellKind::Flag, word) = expr {
                return Ok(ScalarCell(CellKind::Flag, *word));
            }
            let Scalar::Column(source, column, CellKind::Number) = expr else {
                panic!("unexpected residual evaluation");
            };
            assert_eq!((*source, *column), (0.into(), 0.into()));
            Ok(ScalarCell(
                CellKind::Number,
                if u32::from(rows[0]) == 0 {
                    5_u64.into()
                } else {
                    9_u64.into()
                },
            ))
        },
        |pair, _| {
            emitted.push(pair.map(u32::from));
            if matches!(emitted.len(), 1 | 6) {
                Err(OperatorFault::NotRun)
            } else {
                Ok(())
            }
        },
    ));
    assert_eq!(policy.observer(), &Calls(SORTED, 3));
    assert_eq!(policy.observer(), &Calls(PUSHED, 2));
    assert_eq!(
        emitted,
        [[0, 0], [0, 0], [0, 1], [1, 0], [1, 1], [0, 0], [0, 0]]
    );
}

#[test]
fn a_false_constant_stops_both_paths_before_the_next_operand_or_publication() {
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let shape: Shape = vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]
    .into();
    let table = TestTable::from_rows(&shape, &[&[1]]);
    let reader = table.reader();
    let columns = [
        SourceColumns(vec![reader.column(0.into())]),
        SourceColumns(vec![reader.column(0.into())]),
    ];
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
        empty: EmptySymbols::None,
    };
    let compiler = flat_tests::open_compiler(&flat, &columns);
    let mut seen = Vec::new();
    {
        let policy = super::factory::new(Off);
        let mut paths = binding::open(
            &policy,
            &[&reader, &reader],
            ctx,
            &compiler,
            |term, _| {
                let Scalar::Value(CellKind::Flag, word) = term else {
                    panic!("unexpected pair evaluation")
                };
                seen.push(u64::from(*word));
                if u64::from(*word) == 1 {
                    return Err(OperatorFault::NotRun);
                }
                Ok(ScalarCell(CellKind::Flag, *word))
            },
            |_, _| panic!("a rejected constant must prevent publication"),
        );
        for (first, expected) in [
            (0_u64, Ok(BandHandled::Handled)),
            (1, Err(OperatorFault::NotRun)),
        ] {
            let select = Selection {
                admission: None,
                candidates: Candidates::All,
                multiplicity: Multiplicity::All,
                condition: Scalar::And(
                    Box::new(Scalar::Value(CellKind::Flag, first.into())),
                    Box::new(Scalar::And(
                        Box::new(Scalar::Value(CellKind::Flag, 1_u64.into())),
                        Box::new(Scalar::Compare(
                            Comparator::Less,
                            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
                            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
                        )),
                    )),
                ),
                values: Vec::new(),
            };
            let request = BandRequest {
                select: &select,
                probe: &ProbeMark::Probed(1.into()),
            };
            assert_eq!(paths.sorted(request), expected);
            assert_eq!(paths.pushed(request), expected);
        }
    }
    assert_eq!(seen, [0, 0, 1, 1]);
}

#[test]
fn reversed_equijoin_retries_after_second_publication_without_resetting_evaluation() {
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let shape: Shape = vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]
    .into();
    // The shorter right table drives the exhaustive join. Its first match is
    // (1, 0), so publication must reorder the buffer before the first write.
    let left = TestTable::from_rows(&shape, &[&[9], &[4], &[9]]);
    let right = TestTable::from_rows(&shape, &[&[4], &[9]]);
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
    let compiler = flat_tests::open_compiler(&flat, &columns);
    let select = Selection {
        admission: None,
        candidates: Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
        multiplicity: Multiplicity::All,
        condition: Scalar::And(
            Box::new(Scalar::Value(CellKind::Flag, 1_u64.into())),
            Box::new(Scalar::Compare(
                Comparator::Equal,
                Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
                Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
            )),
        ),
        values: Vec::new(),
    };
    let request = BandRequest {
        select: &select,
        probe: &ProbeMark::Unmarked,
    };
    let evaluations = Cell::new(0_usize);
    let mut discarded = Vec::new();
    let mut attempts = Vec::new();
    let mut published = Vec::new();
    {
        let policy = super::factory::new(Off);
        let mut paths = binding::open(
            &policy,
            &readers.each_ref(),
            ctx,
            &compiler,
            {
                let counter = &evaluations;
                let mut calls = 0;
                move |term, _| {
                    let Scalar::Value(CellKind::Flag, word) = term else {
                        panic!("unexpected residual after matching the join keys");
                    };
                    calls += 1;
                    counter.set(calls);
                    Ok(ScalarCell(CellKind::Flag, *word))
                }
            },
            |pair, _| {
                let rows = pair.map(u32::from);
                attempts.push(rows);
                if attempts.len() == 2 {
                    // Mirror the worker writer, which releases the partial table on error.
                    discarded = std::mem::take(&mut published);
                    return Err(OperatorFault::NotRun);
                }
                published.push(rows);
                Ok(())
            },
        );
        assert_eq!(paths.pushed(request), Err(OperatorFault::NotRun));
        assert_eq!(evaluations.get(), 1);
        assert_eq!(paths.pushed(request), Ok(BandHandled::Handled));
        assert_eq!(evaluations.get(), 2);
    }
    assert_eq!(attempts, [[0, 1], [1, 0], [0, 1], [1, 0], [2, 1]]);
    assert_eq!(discarded, [[0, 1]]);
    assert_eq!(published, [[0, 1], [1, 0], [2, 1]]);
}
mod attempts;

#[test]
fn symbol_join_matches_both_empty_spellings_in_order_and_rejects_nulls() {
    let shape: Shape = vec![ShapeColumn {
        name: "word".to_owned().into(),
        kind: CellKind::Symbol,
    }]
    .into();
    let left = TestTable::from_rows(&shape, &[&[4], &[9], &[u64::MAX], &[8]]);
    let right = TestTable::from_rows(&shape, &[&[9], &[4], &[u64::MAX]]);
    let readers = [left.reader(), right.reader()];
    let columns = readers
        .each_ref()
        .map(|reader| SourceColumns(vec![reader.column(0.into())]));
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
        empty: EmptySymbols::Pair {
            ordinary: 4.into(),
            absent: 9.into(),
        },
    };
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let compiler = flat_tests::open_compiler(&flat, &columns);
    let policy = super::factory::new(Off);
    for candidates in [
        Candidates::All,
        Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        },
    ] {
        let select = Selection {
            admission: None,
            candidates,
            multiplicity: Multiplicity::All,
            condition: Scalar::Compare(
                Comparator::Equal,
                Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Symbol)),
                Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Symbol)),
            ),
            values: Vec::new(),
        };
        let mut published = Vec::new();
        {
            let mut paths = binding::open(
                &policy,
                &readers.each_ref(),
                ctx,
                &compiler,
                |_, _| panic!("exact normalized key needs no residual"),
                |pair, _| {
                    published.push(pair.map(u32::from));
                    Ok(())
                },
            );
            assert_eq!(
                paths.pushed(BandRequest {
                    select: &select,
                    probe: &ProbeMark::Unmarked
                }),
                Ok(BandHandled::Handled)
            );
        }
        assert_eq!(published, [[0, 0], [0, 1], [1, 0], [1, 1]]);
    }
}
