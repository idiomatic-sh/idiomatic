//! Reject unaddressable conditions before emitting a pair.
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::schema::{BandHandled, PairPhase};
use crate::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanInputs, SelectSpec};
use crate::kernels::schema::SelectScratch;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName, SelectArguments};
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{test_dispatch, test_kernels, test_operations};
use instrumentation::Off;
use ryo_table::table::types::{CellKind, KeyReach};
use ryo_table::table_write::interface::TableWriteServicePort as _;

fn check(paths: &mut impl SelectionPathsServicePort, args: &SelectArguments) {
    let mut recipe = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Column(64.into(), 0.into(), CellKind::Flag),
        values: vec![
            Scalar::Column(0.into(), 0.into(), CellKind::Number),
            Scalar::Column(1.into(), 0.into(), CellKind::Number),
        ],
    };
    let invalid = SelectSpec {
        select: &recipe,
        args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    assert_eq!(paths.empty_input(), ScanInputs::Ready);
    assert_eq!(
        paths.run_select_pair(invalid),
        Err(OperatorFault::ShapeMismatch)
    );
    recipe.condition = Scalar::Value(CellKind::Flag, 1.into());
    let valid = SelectSpec {
        select: &recipe,
        args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    assert_eq!(paths.run_select_pair(valid), Ok(BandHandled::Handled));
}

#[test]
fn a_rejected_pair_emits_nothing_before_a_valid_cartesian_scan() {
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let OperatorCall::Select(args) = &work.plan.as_ref()[work.node].call else {
        panic!("expected a select")
    };
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[7], &[2]]);
    let right = TestTable::from_rows(&shape, &[&[9]]);
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(2));
    let worker = test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let state = &mut work.worker.frame_mut().scratch;
    check(
        &mut super::super::super::factory::new(
            &Off,
            &worker,
            &[left.reader(), right.reader()],
            &mut work.context,
            &mut writer,
            SelectScratch {
                seen: &mut state.projected,
                answers: &mut state.answers,
            },
        ),
        args,
    );
    assert_eq!(writer.finish().rows_as_words(), [[7, 9], [2, 9]]);
}
