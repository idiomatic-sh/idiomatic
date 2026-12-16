//! Exercise each worker binding through the selected scan contract.
use super::interface::ScanBindingsServicePort;
use crate::compare::types::Scalar;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::axis::interface::AxisServicePort as _;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort as _;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort as _;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::partition_binding::schema::SlotAvailability;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort as _;
use crate::kernels::concepts::scan_bindings::interface::TraversalPolicies;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort as _;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::schema::SelectScratch;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort as _;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort as _;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test as worker_tests;
use crate::run::service_test::ScanRecorder;
use crate::run::types::TestFrame;
use crate::run::types::{NodeTable, Publication, WriterSlot};
use crate::test_tables::{Store, TestTable, TestWriter};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{builder, test_kernels, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{CellKind, KeyReach, RowHit};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::cell::OnceCell;
use std::ptr;
use std::sync::atomic::Ordering;
use std::thread;

#[test]
fn selected_bindings_are_retained_across_operations() {
    let policies = builder::execution(Recorder::default(), ryo_symbols::factory::new(Off));
    let selected = policies.scans();
    let hierarchy = selected.hierarchy();
    let unary = selected.single_source();
    let paired = selected.paired_columns();
    let sets = selected.sets();
    let selection = selected.selection();
    let worklist = selected.worklist();
    let partitions = selected.partitions();
    check(selected);
    assert!(ptr::eq(selected, policies.scans()));
    assert!(ptr::eq(hierarchy, selected.hierarchy()));
    assert!(ptr::eq(unary, selected.single_source()));
    assert!(ptr::eq(paired, selected.paired_columns()));
    assert!(ptr::eq(sets, selected.sets()));
    assert!(ptr::eq(selection, selected.selection()));
    assert!(ptr::eq(partitions, selected.partitions()));
    assert!(ptr::eq(worklist, selected.worklist()));
}

#[test]
fn scans_reach_the_independently_selected_policies() {
    let (single, unary_calls) = grouping::traced(Projection::All);
    let paired = Recorder::default();
    let axis = Recorder::default();
    let sets = Recorder::default();
    let selection = Recorder::default();
    let partitions = Recorder::default();
    check(&super::factory::new(
        Off,
        TraversalPolicies {
            hierarchy: crate::kernels::concepts::axis::factory::new(axis.clone()),
            worklist: builder::worklist(Off),
        },
        crate::kernels::concepts::unary_binding::factory::new(
            Off,
            ryo_symbols::factory::new(Off),
            single,
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                crate::kernels::concepts::graph_read_binding::factory::new(Off),
            ),
        ),
        builder::paired_columns(paired.clone()),
        crate::kernels::concepts::ordered_sets_binding::factory::new(
            ScanRecorder {
                scope: "sets",
                events: sets.clone(),
            },
            builder::paired_columns(Off),
            crate::run::concepts::writers::factory::new(Off),
            crate::operator_catalog::concepts::output_binding::factory::new(ScanRecorder {
                scope: "sets",
                events: sets.clone(),
            }),
        ),
        crate::kernels::concepts::selection_scan::factory::new(
            selection.clone(),
            crate::kernels::concepts::band::factory::new(Off),
            crate::operator_catalog::concepts::candidate_cursor::factory::new(Off),
            crate::kernels::concepts::flat_eval::factory::new(Off),
        ),
        crate::kernels::concepts::partition_binding::factory::new(ScanRecorder {
            scope: "partitions",
            events: partitions.clone(),
        }),
    ));
    assert_eq!(unary_calls.first_output_fields.load(Ordering::Relaxed), 2);
    assert_eq!(
        recorded_calls(
            &axis,
            "ryo_operators::kernels::concepts::axis::service::run_filled"
        ),
        1
    );
    assert_eq!(
        recorded_calls(
            &selection,
            "ryo_operators::kernels::concepts::selection_scan::service::scan"
        ),
        1
    );
    assert_eq!(
        recorded_calls(
            &paired,
            "ryo_operators::operator_catalog::concepts::paired_columns::service::copy_matching"
        ),
        1
    );
    assert_eq!(
        recorded_calls(
            &sets,
            "ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets"
        ),
        2
    );
    assert_eq!(
        recorded_calls(
            &partitions,
            "ryo_operators::kernels::concepts::partition_binding::service::slots"
        ),
        2
    );
}

fn recorded_calls(recorder: &Recorder, point: &str) -> u64 {
    recorder.snapshot().unwrap().threads[&thread::current().id()].points[point].calls
}

#[test]
fn paired_membership_uses_the_selected_policy_for_build_probe_and_deduplication() {
    let (groups, calls) = grouping::traced(Projection::All);
    let matcher = crate::operator_catalog::concepts::ordered_match_groups::factory::new(
        Off,
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
    );
    let paired = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        matcher,
        groups,
        CompositeProbeReader::default(),
    );
    assert_eq!(membership(&paired, RowHit::Hit), [[7], [3]]);
    assert_eq!(calls.membership.load(Ordering::Relaxed), 4);
    assert_eq!(calls.first.load(Ordering::Relaxed), 5);
}

fn check_hierarchy<A>(binding: &A)
where
    A: AxisBindingServicePort,
{
    let axis = test_operations::workload(OperatorName::Axis, 4, Off).unwrap();
    let bound = &axis.plan.as_ref()[axis.node];
    let OperatorCall::Axis(args) = &bound.call else {
        panic!("expected a hierarchy")
    };
    let tables = &axis.input.tables;
    let mut output = TestWriter::new(&bound.shape);
    assert_eq!(
        A::Walk::<'_, '_, '_, Store, _, _>::from((
            binding,
            &tables[0].reader(),
            Some(&tables[2].reader()).into(),
            Some(tables[1].reader()).into(),
            &axis.input,
            &mut output,
        ))
        .run_filled(args, &bound.source_shapes),
        Ok(())
    );
    let expected = [0_usize, 2].map(|index| {
        let mut row = tables[0].rows_as_words()[index].clone();
        row.push(u64::try_from(index + 1).unwrap());
        row
    });
    assert_eq!(output.finish().rows_as_words(), expected);
}

fn membership(binding: &impl PairedBindingServicePort, hit: RowHit) -> Vec<Vec<u64>> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[1], &[7], &[7], &[3]]);
    let right = TestTable::from_rows(&shape, &[&[3], &[7]]);
    let mut writer = TestWriter::new(&shape);
    pairs::open(binding, &left.reader(), &right.reader(), [], &mut writer)
        .copy_matching(&[0.into()], hit)
        .unwrap();
    writer.finish().rows_as_words()
}

fn selected_rows(binding: &impl SelectionBindingServicePort) -> Vec<Vec<u64>> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[1], &[7], &[7], &[3]]);
    let worker = test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = &work.plan.as_ref()[work.node];
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a selection")
    };
    let readers = [left.reader()];
    let mut writer = TestWriter::new(&shape);
    let state = &mut work.worker.frame_mut().scratch;
    let paths = crate::kernels::concepts::selection_paths::factory::new(
        &worker,
        worker.selection(),
        &readers,
        &mut work.context,
        &mut writer,
        SelectScratch {
            seen: &mut state.projected,
            answers: &mut state.answers,
        },
    );
    let select = Selection {
        admission: None,
        candidates: Candidates::All,
        multiplicity: Multiplicity::All,
        condition: Scalar::Value(CellKind::Flag, 1_u64.into()),
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
    };
    let spec = SelectSpec {
        select: &select,
        args,
        bucketed: [None, None],
        phase: PairPhase::CrossFile,
        reaches: [KeyReach::EveryPiece; 2],
    };
    assert_eq!(test_kernels::selection(binding, paths).scan(spec), Ok(()));
    writer.finish().rows_as_words()
}

fn check<S>(service: &S)
where
    S: ScanBindingsServicePort,
{
    check_hierarchy(service.hierarchy());
    assert_eq!(membership(service.paired_columns(), RowHit::Miss), [[1]]);
    assert_eq!(selected_rows(service.selection()), [[1], [7], [7], [3]]);

    let mut keys = DistinctRows::default();
    let fields = [[7_u64.into(), 7_u64.into()]];
    assert_eq!(
        service.single_source().row_groups().first_output_fields(
            &mut keys,
            &fields,
            &[0.into()],
            0.into()
        ),
        Occurrence::First
    );
    assert_eq!(
        service.single_source().row_groups().first_output_fields(
            &mut keys,
            &fields,
            &[0.into()],
            1.into()
        ),
        Occurrence::Repeated
    );
    let worker = test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let mut work = test_operations::workload(OperatorName::Rows, 3, Off).unwrap();
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    assert_eq!(
        <S::Partitions as PartitionBindingServicePort>::Probe::from((
            service.partitions(),
            &*frame.buffers
        ))
        .slots(&[work.node]),
        SlotAvailability::Vacant
    );
    assert_eq!(
        <S::Sets as OrderedSetsBindingServicePort>::Session::from((
            service.sets().set_policy(),
            &mut frame
        ))
        .rows(&step),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    let node = &frame.program.as_ref()[frame.node];
    let _slot = frame.buffers.store.ensure_output_slot(
        &mut frame.buffers.scratch,
        WriterSlot::Output(frame.node),
        &node.shape,
    );
    assert_eq!(
        <S::Sets as OrderedSetsBindingServicePort>::Session::from((
            service.sets().set_policy(),
            &mut frame
        ))
        .rows(&step),
        Ok(())
    );
    worker_tests::publisher(&builder::evaluator(Off), frame.buffers).install(
        frame.node,
        Publication(frame.output),
        StepScope::PerFile,
    );
    let NodeTable::Materialized(table) = work.worker.table(work.node) else {
        panic!("missing published literal output")
    };
    assert_eq!(table.rows_as_words(), [[1], [2], [3]]);
    assert_eq!(
        <S::Partitions as PartitionBindingServicePort>::Probe::from((
            service.partitions(),
            work.worker.frame()
        ))
        .slots(&[work.node]),
        SlotAvailability::Occupied
    );
}
