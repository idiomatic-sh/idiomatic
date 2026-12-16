//! The `band_paths` service's behavior through its contract.

use super::interface::BandPathsServicePort;
use super::service;
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::band::schema::BandSide;
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairContext, PairPhase};
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::{KeyReach, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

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

fn check(paths: &mut impl BandPathsServicePort) {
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
        .map(|reader| vec![reader.column(0.into())]);
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let mut emitted = Vec::new();
    check(&mut super::factory::new(
        &Off,
        Some(readers.each_ref()),
        ctx,
        &crate::kernels::concepts::flat_eval::factory::new(&Off, &columns),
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
    assert_eq!(
        emitted,
        [[0, 0], [0, 0], [0, 1], [1, 0], [1, 1], [0, 0], [0, 0]]
    );
}

#[test]
fn a_false_constant_stops_both_paths_before_the_next_operand_or_publication() {
    let shape: Shape = vec![ShapeColumn {
        name: "key".to_owned().into(),
        kind: CellKind::Number,
    }]
    .into();
    let table = TestTable::from_rows(&shape, &[&[1]]);
    let reader = table.reader();
    let columns = [vec![reader.column(0.into())], vec![reader.column(0.into())]];
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    let compiler = crate::kernels::concepts::flat_eval::factory::new(&Off, &columns);
    let mut seen = Vec::new();
    {
        let mut paths = super::factory::new(
            &Off,
            Some([&reader, &reader]),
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
