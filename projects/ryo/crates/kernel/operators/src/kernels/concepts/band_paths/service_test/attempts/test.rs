//! Failure in one attempt must not pin a predicate or skip a row in the next attempt.
use crate::compare::schema::ScalarCell;
use crate::compare::types::{Comparator, Scalar, SourceColumns};
use crate::kernels::concepts::band::schema::{BandHandled, BandRequest, PairPhase};
use crate::kernels::concepts::band_path_binding::interface::BandPathBindingServicePort;
use crate::kernels::concepts::band_paths::interface::BandPathsServicePort as _;
use crate::kernels::concepts::band_paths::types::PairContext;
use crate::kernels::concepts::flat_eval::schema::EmptySymbols;
use crate::kernels::concepts::flat_eval::service_test as flat_tests;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::table::types::{CellKind, KeyReach, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::cell::{Cell, RefCell};

#[test]
fn both_paths_restart_after_a_partial_write_and_accept_a_new_predicate() {
    let binding = super::super::super::factory::new(Off);
    check(&binding);
}

fn selection(condition: Scalar) -> Selection {
    Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition,
        values: Vec::new(),
    }
}

fn comparison(op: Comparator) -> Selection {
    selection(Scalar::Compare(
        op,
        Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
        Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
    ))
}

fn check<B>(policy: &B)
where
    B: BandPathBindingServicePort,
{
    let flat = crate::kernels::concepts::flat_eval::factory::new(Off);
    let shape = test_dispatch::numeric_shape(1);
    let sources: [&[&[u64]]; 2] = [&[&[5], &[7], &[8], &[11]], &[&[6], &[9]]];
    let [left, right] = sources.map(|rows| TestTable::from_rows(&shape, rows));
    let readers = [left.reader(), right.reader()];
    let inputs = readers.each_ref();
    let columns = inputs.map(|reader| SourceColumns(vec![reader.column(0.into())]));
    let ctx = PairContext {
        columns: &columns,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
        empty: EmptySymbols::None,
    };
    let compiler = flat_tests::open_compiler(&flat, &columns);
    let attempts = RefCell::new(Vec::new());
    let reject_second = Cell::new(false);
    let eval = |term: &Scalar, rows: &[RowNumber]| {
        if let Scalar::Value(CellKind::Flag, word) = term {
            return Ok(ScalarCell(CellKind::Flag, *word));
        }
        let Scalar::Column(source, column, CellKind::Number) = term else {
            panic!("unexpected residual evaluation")
        };
        assert_eq!(*column, 0.into());
        let side = usize::from(*source);
        let row = usize::try_from(u32::from(rows[side])).unwrap();
        let value = sources[side][row][0];
        Ok(ScalarCell(CellKind::Number, value.into()))
    };
    let emit = |pair: [RowNumber; 2], _: &mut _| {
        let mut writes = attempts.borrow_mut();
        writes.push(pair.map(u32::from));
        if writes.len() == 2 && reject_second.replace(false) {
            Err(OperatorFault::NotRun)
        } else {
            Ok(())
        }
    };
    let mut paths = B::Paths::from((policy, inputs.as_slice(), ctx, &compiler, eval, emit));
    let below = BandRequest {
        select: &comparison(Comparator::Less),
        probe: &ProbeMark::Probed(1.into()),
    };
    let above = BandRequest {
        select: &comparison(Comparator::Greater),
        probe: &ProbeMark::Probed(0.into()),
    };
    let all = BandRequest {
        select: &selection(Scalar::Value(CellKind::Flag, 1_u64.into())),
        probe: &ProbeMark::Unmarked,
    };
    let none = BandRequest {
        select: &selection(Scalar::Value(CellKind::Flag, 0_u64.into())),
        probe: &ProbeMark::Unmarked,
    };
    // For each left value retain the first larger right value.
    let smaller = [[0, 0], [1, 1], [2, 1]];
    assert_eq!(paths.sorted(below), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), smaller);
    reject_second.set(true);
    assert_eq!(paths.sorted(below), Err(OperatorFault::NotRun));
    assert_eq!(attempts.take(), [[0, 0], [1, 1]]);
    assert_eq!(paths.sorted(below), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), smaller);
    // Reverse the probe so both right values drive the evaluator.
    assert_eq!(paths.sorted(above), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), [[1, 0], [3, 1]]);

    let product = [
        [0, 0],
        [0, 1],
        [1, 0],
        [1, 1],
        [2, 0],
        [2, 1],
        [3, 0],
        [3, 1],
    ];
    assert_eq!(paths.pushed(all), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), product);
    reject_second.set(true);
    assert_eq!(paths.pushed(all), Err(OperatorFault::NotRun));
    assert_eq!(attempts.take(), [[0, 0], [0, 1]]);
    assert_eq!(paths.pushed(all), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), product);
    assert_eq!(paths.pushed(none), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), Vec::<[u32; 2]>::new());
    assert_eq!(paths.pushed(all), Ok(BandHandled::Handled));
    assert_eq!(attempts.take(), product);
}
