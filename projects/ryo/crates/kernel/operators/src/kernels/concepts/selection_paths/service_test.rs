//! A declined pair leaves the same writer and projection state ready for a general scan.
use super::interface::SelectionPathsServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::types::Scalar;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, PairPhase};
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::types::SelectScratch;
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
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::ops::Index;

fn request<'a>(select: &'a Selection, args: &'a SelectArguments) -> SelectSpec<'a> {
    SelectSpec {
        select,
        args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    }
}

fn check_single(
    paths: &mut impl SelectionPathsServicePort,
    rejected: &mut impl SelectionPathsServicePort,
    args: &SelectArguments,
) {
    let mut recipe = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
        plan: std::sync::Arc::default(),
    };
    let spec = request(&recipe, args);
    assert_eq!(paths.empty_input(), ScanReadiness::Ready);
    assert_eq!(paths.run_select_pair(spec), Ok(BandHandled::Fallback));
    recipe.values[0] = Scalar::Column(1.into(), 0.into(), CellKind::Number);
    let invalid = request(&recipe, args);
    assert_eq!(
        rejected.run_select_general(invalid),
        Err(OperatorFault::MissingInput)
    );
    // A single-source distinct projection must resolve to source columns before opening its writer.
    recipe.multiplicity = Multiplicity::Distinct;
    recipe.values[0] = Scalar::Value(CellKind::Number, 7.into());
    let unresolved = request(&recipe, args);
    assert_eq!(
        paths.run_select_general(unresolved),
        Err(OperatorFault::ShapeMismatch)
    );
    recipe.multiplicity = Multiplicity::All;
    recipe.values[0] = Scalar::Column(0.into(), 0.into(), CellKind::Number);
    let valid = request(&recipe, args);
    assert_eq!(paths.run_select_general(valid), Ok(()));
}

#[test]
fn a_declined_pair_and_failed_projection_do_not_publish_extra_rows() {
    let [mut work, mut invalid] =
        [(); 2].map(|()| test_operations::workload(OperatorName::Select, 4, Off).unwrap());
    let bound = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a select")
    };
    let shape = test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[7], &[2], &[7]]);
    let [mut writer, mut rejected] = [(); 2].map(|()| TestWriter::new(&shape));
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let state = &mut work.worker.frame_mut().scratch;
    let other = &mut invalid.worker.frame_mut().scratch;
    check_single(
        &mut open(
            &crate::kernels::concepts::selection_paths::factory::new(Off),
            &worker,
            worker.selection(),
            &[table.reader()],
            &mut work.context,
            &mut writer,
            SelectScratch::from(&mut *state),
        ),
        &mut open(
            &crate::kernels::concepts::selection_paths::factory::new(Off),
            &worker,
            worker.selection(),
            &[table.reader()],
            &mut invalid.context,
            &mut rejected,
            SelectScratch::from(&mut *other),
        ),
        args,
    );
    assert_eq!(rejected.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    assert_eq!(writer.finish().rows_as_words(), [[7], [2], [7]]);
}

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
        plan: std::sync::Arc::default(),
    };
    let invalid = request(&recipe, args);
    assert_eq!(paths.empty_input(), ScanReadiness::Ready);
    assert_eq!(
        paths.run_select_pair(invalid),
        Err(OperatorFault::ShapeMismatch)
    );
    assert_eq!(
        paths.run_select_general(invalid),
        Err(OperatorFault::MissingInput)
    );
    recipe.condition = Scalar::Value(CellKind::Flag, 0.into());
    let filtered = request(&recipe, args);
    assert_eq!(paths.run_select_general(filtered), Ok(()));
    recipe.condition = Scalar::Value(CellKind::Flag, 1.into());
    let valid = request(&recipe, args);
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
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let state = &mut work.worker.frame_mut().scratch;
    check(
        &mut open(
            &crate::kernels::concepts::selection_paths::factory::new(Off),
            &worker,
            worker.selection(),
            &[left.reader(), right.reader()],
            &mut work.context,
            &mut writer,
            SelectScratch::from(&mut *state),
        ),
        args,
    );
    assert_eq!(writer.finish().rows_as_words(), [[7, 9], [2, 9]]);
}

#[test]
fn distinct_pairs_keep_the_first_projected_row_even_with_no_output_columns() {
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let OperatorCall::Select(args) = &work.plan.as_ref()[work.node].call else {
        panic!("expected a select")
    };
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[7], &[2], &[7]]);
    let right = TestTable::from_rows(&shape, &[&[9]]);
    let readers = [left.reader(), right.reader()];
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    // Reuse the same distinct scratch across scans. No row may survive into the next scan.
    for (multiplicity, width, expected) in [
        (Multiplicity::Distinct, 1, vec![vec![7], vec![2]]),
        (Multiplicity::All, 1, vec![vec![7], vec![2], vec![7]]),
        (Multiplicity::Distinct, 0, vec![vec![]]),
        (Multiplicity::All, 0, vec![vec![], vec![], vec![]]),
        (Multiplicity::Distinct, 5, vec![vec![7; 5], vec![2; 5]]),
        (Multiplicity::Distinct, 1, vec![vec![7], vec![2]]),
    ] {
        let recipe = Selection {
            admission: None,
            candidates: Candidates::All,
            multiplicity,
            condition: Scalar::Value(CellKind::Flag, 1.into()),
            values: std::iter::repeat_with(|| Scalar::Column(0.into(), 0.into(), CellKind::Number))
                .take(width)
                .collect(),
            plan: std::sync::Arc::default(),
        };
        let spec = request(&recipe, args);
        let mut writer = TestWriter::new(&test_dispatch::numeric_shape(width));
        let state = &mut work.worker.frame_mut().scratch;
        assert_eq!(
            open(
                &crate::kernels::concepts::selection_paths::factory::new(Off),
                &worker,
                worker.selection(),
                &readers,
                &mut work.context,
                &mut writer,
                SelectScratch::from(&mut *state),
            )
            .run_select_pair(spec),
            Ok(BandHandled::Handled)
        );
        assert_eq!(writer.finish().rows_as_words(), expected);
    }
}

#[test]
fn missing_second_projection_discards_the_partial_pair_in_both_modes() {
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let OperatorCall::Select(args) = &work.plan.as_ref()[work.node].call else {
        panic!("expected a select")
    };
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[7]]);
    let right = TestTable::from_rows(&shape, &[&[9]]);
    let readers = [left.reader(), right.reader()];
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    for multiplicity in [Multiplicity::All, Multiplicity::Distinct] {
        let recipe = Selection {
            admission: None,
            candidates: Candidates::All,
            multiplicity,
            condition: Scalar::Value(CellKind::Flag, 1.into()),
            values: vec![
                Scalar::Column(0.into(), 0.into(), CellKind::Number),
                Scalar::Column(2.into(), 0.into(), CellKind::Number),
            ],
            plan: std::sync::Arc::default(),
        };
        let mut writer = TestWriter::new(&test_dispatch::numeric_shape(2));
        let state = &mut work.worker.frame_mut().scratch;
        assert_eq!(
            open(
                &crate::kernels::concepts::selection_paths::factory::new(Off),
                &worker,
                worker.selection(),
                &readers,
                &mut work.context,
                &mut writer,
                SelectScratch::from(&mut *state),
            )
            .run_select_pair(request(&recipe, args)),
            Err(OperatorFault::MissingInput)
        );
        assert_eq!(writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
    }
}

/// Exercise the same selected session constructor as the kernel worker.
pub(crate) fn open<'a, O, B, S, W, R, T>(
    policy: &'a T,
    owner: &'a O,
    policies: &'a B,
    inputs: &'a [S],
    resources: &'a mut R,
    writer: &'a mut W,
    scratch: SelectScratch<'a>,
) -> T::Session<'a, O, B, S, W, R>
where
    T: SelectionPathsBindingServicePort,
    O: EvaluationBindingServicePort + GroupWorkerServicePort + 'a,
    B: SelectionBindingServicePort + 'a,
    S: TableRead + 'a,
    W: ProjectionWriterServicePort + 'a,
    R: FileResourcesServicePort + 'a,
{
    T::Session::from((policy, owner, policies, inputs, resources, writer, scratch))
}
