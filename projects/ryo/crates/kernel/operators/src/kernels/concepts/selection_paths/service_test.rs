//! A declined pair leaves the same writer and projection state ready for a general scan.
use super::interface::SelectionPathsServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::types::{Comparator, Scalar};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::band::schema::{BandHandled, PairPhase};
use crate::kernels::concepts::flat_eval::schema::INLINE_TABLE_CURSORS;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::types::SelectScratch;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, SelectPlan, Selection,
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
use std::sync::Arc;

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
        plan: Arc::default(),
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
        plan: Arc::default(),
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
            plan: Arc::default(),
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
            plan: Arc::default(),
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

#[test]
fn compiled_select_executes_wide_arity_pair_plan() {
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a select")
    };
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let paths_policy = crate::kernels::concepts::selection_paths::factory::new(Off);

    let wide_width = INLINE_TABLE_CURSORS + 2_usize;
    let wide_shape = test_dispatch::numeric_shape(wide_width);
    let left_rows: Vec<Vec<u64>> = vec![
        vec![1, 10, 2, 3, 4, 5, 6, 7, 8, 101],
        vec![2, 20, 2, 3, 4, 5, 6, 7, 8, 202],
        vec![3, 10, 2, 3, 4, 5, 6, 7, 8, 303],
    ];
    let right_rows: Vec<Vec<u64>> = vec![
        vec![1, 90, 2, 3, 4, 5, 6, 7, 8, 901],
        vec![3, 90, 2, 3, 4, 5, 6, 7, 8, 903],
    ];
    let left_slices: Vec<&[u64]> = left_rows.iter().map(Vec::as_slice).collect();
    let right_slices: Vec<&[u64]> = right_rows.iter().map(Vec::as_slice).collect();
    let left = TestTable::from_rows(&wide_shape, &left_slices);
    let right = TestTable::from_rows(&wide_shape, &right_slices);

    let condition = Scalar::And(
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
        )),
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Number)),
            Box::new(Scalar::Value(CellKind::Number, 10_u64.into())),
        )),
    );
    let values = vec![
        Scalar::Column(0.into(), 9.into(), CellKind::Number),
        Scalar::Column(1.into(), 9.into(), CellKind::Number),
    ];
    let candidates = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let plan = Arc::new(SelectPlan::from((
        &condition,
        values.as_slice(),
        &candidates,
        Multiplicity::Distinct,
    )));
    assert!(plan.pair.is_some());
    let recipe = Selection {
        admission: None,
        candidates,
        multiplicity: Multiplicity::Distinct,
        condition,
        values,
        plan,
    };
    let out_shape = test_dispatch::numeric_shape(2);
    let mut writer = TestWriter::new(&out_shape);
    let readers = [left.reader(), right.reader()];
    let state = &mut work.worker.frame_mut().scratch;
    assert_eq!(
        open(
            &paths_policy,
            &worker,
            worker.selection(),
            &readers,
            &mut work.context,
            &mut writer,
            SelectScratch::from(&mut *state),
        )
        .run_select_pair(request(&recipe, args)),
        Ok(BandHandled::Handled)
    );
    assert_eq!(writer.finish().rows_as_words(), [[101, 901], [303, 903]]);
}

#[test]
fn compiled_select_executes_three_source_general_fallback() {
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a select")
    };
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let paths_policy = crate::kernels::concepts::selection_paths::factory::new(Off);
    let narrow_shape = test_dispatch::numeric_shape(1);
    let out_shape = test_dispatch::numeric_shape(2);
    let table_a = TestTable::from_rows(&narrow_shape, &[&[5], &[6]]);
    let table_b = TestTable::from_rows(&narrow_shape, &[&[5]]);
    let table_c = TestTable::from_rows(&narrow_shape, &[&[5]]);
    let tri_cond = Scalar::And(
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Number)),
            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
        )),
        Box::new(Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(1.into(), 0.into(), CellKind::Number)),
            Box::new(Scalar::Column(2.into(), 0.into(), CellKind::Number)),
        )),
    );
    let tri_vals = vec![
        Scalar::Column(0.into(), 0.into(), CellKind::Number),
        Scalar::Column(2.into(), 0.into(), CellKind::Number),
    ];
    let tri_plan = Arc::new(SelectPlan::from((
        &tri_cond,
        tri_vals.as_slice(),
        &Candidates::All,
        Multiplicity::All,
    )));
    let tri_recipe = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: tri_cond,
        values: tri_vals,
        plan: tri_plan,
    };
    let mut tri_writer = TestWriter::new(&out_shape);
    let tri_readers = [table_a.reader(), table_b.reader(), table_c.reader()];
    let state = &mut work.worker.frame_mut().scratch;
    assert_eq!(
        open(
            &paths_policy,
            &worker,
            worker.selection(),
            &tri_readers,
            &mut work.context,
            &mut tri_writer,
            SelectScratch::from(&mut *state),
        )
        .run_select_general(request(&tri_recipe, args)),
        Ok(())
    );
    assert_eq!(tri_writer.finish().rows_as_words(), [[5, 5]]);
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
