//! Exercise each worker binding through the selected scan contract.
use super::interface::ScanBindingsServicePort;
use crate::compare::types::Scalar;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernels::concepts::axis::interface::AxisServicePort as _;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::execution_policies::service_test::{Loans, TracePolicy};
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort as _;
use crate::kernels::concepts::keyed::interface::{KeyedProbeServicePort, KeyedServicePort};
use crate::kernels::concepts::keyed::schema::{
    PairEquijoinColumns, PairTarget, ProbeEligibility, ProbePlan, ProbeTarget,
};
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::partition_binding::schema::SlotAvailability;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort as _;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::scan_bindings::interface::{ProbePolicies, TraversalPolicies};
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort as _;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort as _;
use crate::kernels::concepts::traversal_binding::types::OrderedLoan;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectScratch;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::capture_dictionary;
use crate::operator_catalog::concepts::capture_walk;
use crate::operator_catalog::concepts::occurrence_sink;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelServicePort;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelSessionServicePort;
use crate::operator_catalog::concepts::output_binding::factory as outputs;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::service_test as pairs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::StepScope;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort as _;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test as worker_tests;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::FileBuffers;
use crate::run::types::RunPhase;
use crate::run::types::TestFrame;
use crate::run::types::{NodeTable, Publication, WriterSlot};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use crate::test_tables::{Store, TestTable, TestWriter};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{run_factory, test_kernels, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::{CellKind, KeyReach, RowHit};
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;
use std::fmt::{Debug, Formatter, Result as FormatResult};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::Ordering;

const ELIGIBILITY: &str =
    "ryo_operators::kernels::concepts::keyed::service::pair_probe_eligibility";
const SLOT: &str = "ryo_operators::kernels::concepts::partition_binding::service::slots";
const BIND: &str = "ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets";
const AXIS: &str = "ryo_operators::kernels::concepts::axis::service::run_filled";
const MATCH: &str =
    "ryo_operators::operator_catalog::concepts::paired_columns::service::copy_matching";
const SELECT: &str = "ryo_operators::kernels::concepts::selection_scan::service::scan";

#[test]
fn selected_bindings_are_retained_across_operations() {
    let policies = run_factory::execution(Recorder::default(), crate::kernel_fixture::symbols(Off));
    let selected = policies.scans();
    let hierarchy = selected.hierarchy();
    let unary = selected.single_source();
    let paired = selected.paired_columns();
    let sets = selected.sets();
    let selection = selected.selection();
    let ordered = selected.ordered();
    let worklist = selected.worklist();
    let keyed = selected.keyed();
    let partitions = selected.partitions();
    check_operations(selected);
    assert!(ptr::eq(selected, policies.scans()));
    assert!(ptr::eq(hierarchy, selected.hierarchy()));
    assert!(ptr::eq(unary, selected.single_source()));
    assert!(ptr::eq(paired, selected.paired_columns()));
    assert!(ptr::eq(sets, selected.sets()));
    assert!(ptr::eq(selection, selected.selection()));
    assert!(ptr::eq(keyed, selected.keyed()));
    assert!(ptr::eq(partitions, selected.partitions()));
    assert!(ptr::eq(ordered, selected.ordered()));
    assert!(ptr::eq(worklist, selected.worklist()));
}

fn traced<B>(inner: B, limit: usize) -> TracePolicy<B> {
    TracePolicy {
        inner,
        calls: Arc::default(),
        limit,
    }
}

#[test]
fn scans_reach_the_independently_selected_policies() {
    let (single, unary_calls) = grouping::traced(Projection::All);
    let [paired, axis, sets, selection, partitions, worklist, keyed] =
        std::array::from_fn(|_| Recorder::default());
    let set_observer = ScanRecorder {
        scope: "sets",
        events: sets.clone(),
    };
    check(&super::factory::new(
        Off,
        TraversalPolicies {
            ordered: traced(Off, 1),
            hierarchy: crate::kernels::concepts::axis::factory::new(axis.clone()),
            worklist: traced(run_factory::worklist(worklist.clone()), 1),
        },
        crate::kernels::concepts::unary_binding::factory::new(
            ScanRecorder {
                scope: "unary",
                events: Recorder::default(),
            },
            crate::kernel_fixture::symbols(Off),
            single,
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                crate::kernels::concepts::graph_read_binding::factory::new(Off),
            ),
            capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
            occurrence_sink::factory::new(Off),
        ),
        traced(
            crate::operator_catalog::concepts::paired_columns::factory::new(
                paired.clone(),
                crate::operator_catalog::concepts::ordered_match_groups::factory::new(
                    Off,
                    crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
                ),
                crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
                CompositeProbeReader::default(),
            ),
            3,
        ),
        traced(
            crate::kernels::concepts::ordered_sets_binding::factory::new(
                set_observer.clone(),
                run_factory::paired_columns(Off),
                crate::run::concepts::writers::factory::new(Off),
                outputs::new(
                    set_observer,
                    BaseWriter::default(),
                    RowsWriter::default(),
                    UnionWriter::default(),
                ),
            ),
            2,
        ),
        crate::kernels::concepts::selection_scan::factory::new(
            selection.clone(),
            crate::kernels::concepts::band::factory::new(Off),
            crate::kernels::concepts::band_paths::factory::new(Off),
            crate::operator_catalog::concepts::candidate_cursor::factory::new(Off),
            crate::kernels::concepts::flat_eval::factory::new(Off),
        ),
        ProbePolicies {
            keyed: traced(
                crate::kernels::concepts::keyed::factory::new(ScanRecorder {
                    scope: "keyed",
                    events: keyed.clone(),
                }),
                1,
            ),
            partitions: crate::kernels::concepts::partition_binding::factory::new(
                ScanRecorder {
                    scope: "partitions",
                    events: partitions.clone(),
                },
                crate::run::concepts::writers::factory::new(Off),
            ),
        },
    ));
    assert_eq!(unary_calls.first_output_fields.load(Ordering::Relaxed), 2);
    assert_eq!(
        worklist,
        Calls(
            "ryo_operators::kernels::concepts::worklist_kernel::service::write_worklist",
            1
        )
    );
    assert_eq!(keyed, Calls(ELIGIBILITY, 1));
    assert_eq!(axis, Calls(AXIS, 1));
    assert_eq!(selection, Calls(SELECT, 1));
    assert_eq!(paired, Calls(MATCH, 1));
    assert_eq!(sets, Calls(BIND, 2));
    assert_eq!(partitions, Calls(SLOT, 2));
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
    let paths_policy = crate::kernels::concepts::selection_paths::factory::new(Off);
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let mut work = test_operations::workload(OperatorName::Select, 4, Off).unwrap();
    let bound = &work.plan.as_ref()[work.node];
    let OperatorCall::Select(args) = &bound.call else {
        panic!("expected a selection")
    };
    let readers = [left.reader()];
    let mut writer = TestWriter::new(&shape);
    let state = &mut work.worker.frame_mut().scratch;
    let paths = crate::kernels::concepts::selection_paths::service_test::open(
        &paths_policy,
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
        plan: Arc::default(),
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

#[derive(Debug)]
struct ScopedCalls(&'static str, Calls);

impl PartialEq<ScopedCalls> for ScanRecorder {
    fn eq(&self, other: &ScopedCalls) -> bool {
        self.scope == other.0 && self.events == other.1
    }
}

impl Debug for ScanRecorder {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.debug_struct("ScanRecorder")
            .field("scope", &self.scope)
            .field("events", &self.events)
            .finish()
    }
}

fn check(
    service: &impl ScanBindingsServicePort<
        Axis: AxisBindingServicePort<Kit = Recorder>,
        Unary: ObservationServicePort<Kit = ScanRecorder>,
        Paired: ObservationServicePort<Kit = Recorder> + Debug + PartialEq<Loans>,
        Sets: ObservationServicePort<Kit = ScanRecorder> + Debug + PartialEq<Loans>,
        Worklist: Debug + PartialEq<Loans>,
        Ordered: Debug + PartialEq<Loans>,
        Selection: ObservationServicePort<Kit = Recorder>,
        Keyed: KeyedServicePort<Kit = ScanRecorder> + Debug + PartialEq<Loans>,
        Partitions: PartitionBindingServicePort<Kit = ScanRecorder>,
    >,
) {
    assert_eq!(service.single_source().operation_observer().scope, "unary");
    assert_eq!(
        service.partitions().observer(),
        &ScopedCalls("partitions", Calls(SLOT, 0))
    );
    assert_eq!(
        service.sets().operation_observer(),
        &ScopedCalls("sets", Calls(BIND, 0))
    );
    assert_eq!(service.hierarchy().observer(), &Calls(AXIS, 0));
    assert_eq!(
        service.paired_columns().operation_observer(),
        &Calls(MATCH, 0)
    );
    assert_eq!(service.selection().operation_observer(), &Calls(SELECT, 0));
    assert_eq!(service.paired_columns(), &Loans(0));
    assert_eq!(service.sets(), &Loans(0));
    assert_eq!(
        service.keyed().observer(),
        &ScopedCalls("keyed", Calls(ELIGIBILITY, 0))
    );
    assert_eq!(service.keyed(), &Loans(0));
    check_operations(service);
    assert_eq!(service.keyed(), &Loans(1));
    assert_eq!(
        service.keyed().observer(),
        &ScopedCalls("keyed", Calls(ELIGIBILITY, 1))
    );
    assert_eq!(service.paired_columns(), &Loans(1));
    assert_eq!(service.sets(), &Loans(2));
    assert_eq!(service.ordered(), &Loans(0));
    assert_eq!(service.worklist(), &Loans(0));
    assert_eq!(
        service.partitions().observer(),
        &ScopedCalls("partitions", Calls(SLOT, 2))
    );
    assert_eq!(
        service.sets().operation_observer(),
        &ScopedCalls("sets", Calls(BIND, 2))
    );
    assert_eq!(service.hierarchy().observer(), &Calls(AXIS, 1));
    assert_eq!(
        service.paired_columns().operation_observer(),
        &Calls(MATCH, 1)
    );
    assert_eq!(service.selection().operation_observer(), &Calls(SELECT, 1));
    check_traversal_outcomes(service);
}

fn run_traversal(
    kind: OperatorName,
    service: impl ScanBindingsServicePort,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    crate::kernels::concepts::execution_policies::service_test::run_configured(
        kind,
        2,
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        service,
        crate::run::concepts::writers::factory::new(Off),
    )
}

fn check_traversal_outcomes(
    service: &impl ScanBindingsServicePort<
        Ordered: Debug + PartialEq<Loans>,
        Worklist: Debug + PartialEq<Loans>,
        Sets: Debug + PartialEq<Loans>,
        Paired: Debug + PartialEq<Loans>,
    >,
) {
    let output = run_traversal(OperatorName::Worklist, service.clone()).unwrap();
    // Only the worklist consumes a second pair. The ordered policy remains untouched.
    assert_eq!(service.paired_columns(), &Loans(2));
    assert_eq!(service.ordered(), &Loans(0));
    let NodeTable::Materialized(rows) = output else {
        panic!("worklist must publish both transitions");
    };
    assert_eq!(
        rows.rows_as_words(),
        [[0, 0, 1, 0, 0, 0], [0, 0, 1, 1, 0, 0]]
    );
    let rejected = run_traversal(OperatorName::OrderedDfs, service.clone());
    assert!(matches!(rejected, Err(OperatorFault::WrongBinding)));
    assert_eq!(service.worklist(), &Loans(1));
    assert_eq!(service.sets(), &Loans(2));
    assert_eq!(service.ordered(), &Loans(1));
    assert_eq!(service.paired_columns(), &Loans(3));
}

fn check_grouping(service: &impl ScanBindingsServicePort) {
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
}

fn check_operations<S>(service: &S)
where
    S: ScanBindingsServicePort,
{
    check_hierarchy(service.hierarchy());
    assert_eq!(membership(service.paired_columns(), RowHit::Miss), [[1]]);
    assert_eq!(selected_rows(service.selection()), [[1], [7], [7], [3]]);

    check_grouping(service);
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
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
        <S::Keyed as KeyedServicePort>::Probe::from((
            service.keyed(),
            &*frame.buffers,
            service.partitions(),
        ))
        .pair_probe_eligibility(
            frame.program,
            &RunPhase::File(0.into()),
            frame.node,
            0.into(),
            1.into()
        ),
        Ok(ProbeEligibility::Skip)
    );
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
    let _slot = crate::run::concepts::writers::service_test::prepare(
        frame.buffers,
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
    worker_tests::publisher(&run_factory::evaluator(Off), frame.buffers).install(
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

/// A traversal refusal observable only if the selected policy reaches execution.
pub(crate) struct RejectOrdered<'a>(&'a TracePolicy<Off>);
impl OrderedDfsKernelServicePort for TracePolicy<Off> {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &self.inner
    }
    type Session<'a, C>
        = RejectOrdered<'a>
    where
        C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a;
}
impl<'a, C> From<(&'a TracePolicy<Off>, OrderedLoan<'a, C>)> for RejectOrdered<'a> {
    fn from((policy, _): (&'a TracePolicy<Off>, OrderedLoan<'a, C>)) -> Self {
        Self(policy)
    }
}
impl<'a> OrderedDfsKernelSessionServicePort<'a> for RejectOrdered<'a> {
    type Kit = Off;
    fn recorder(&self) -> &'a Off {
        &self.0.inner
    }
    fn write_ordered_dfs(
        &mut self,
        _: &OrderedDfsArguments,
        _: &Shape,
        _: &Shape,
    ) -> Result<(), OperatorFault> {
        assert!(self.0.calls.fetch_add(1, Ordering::Relaxed) < self.0.limit);
        Err(OperatorFault::WrongBinding)
    }
}

/// Count actual loans while preserving the worker's selected probe implementation.
pub(crate) struct TracedProbe<P>(P);

impl<W: KeyedServicePort> KeyedServicePort for TracePolicy<W> {
    type Kit = W::Kit;

    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }

    type Probe<'a, S, B>
        = TracedProbe<W::Probe<'a, S, B>>
    where
        Self: 'a,
        S: Tables + 'a,
        B: PartitionBindingServicePort + 'a;
}

impl<'a, W: KeyedServicePort, S: Tables, B: PartitionBindingServicePort>
    From<(&'a TracePolicy<W>, &'a FileBuffers<S>, &'a B)> for TracedProbe<W::Probe<'a, S, B>>
{
    fn from(
        (worker, buffers, partitions): (&'a TracePolicy<W>, &'a FileBuffers<S>, &'a B),
    ) -> Self {
        assert!(worker.calls.fetch_add(1, Ordering::Relaxed) < worker.limit);
        Self(W::Probe::from((&worker.inner, buffers, partitions)))
    }
}

impl<S: Tables, P: KeyedProbeServicePort<S>> KeyedProbeServicePort<S> for TracedProbe<P> {
    fn probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        owner: PlanNodeId,
        arguments: &AntijoinArguments,
        left: &S::Table,
    ) -> Result<ProbePlan<ProbeTarget<'a, S>>, OperatorFault> {
        self.0.probe_target(program, phase, owner, arguments, left)
    }
    fn pair_equijoin_columns(
        &self,
        candidates: &Candidates,
        partner: SourceOrdinal,
        source_shapes: &[Shape],
    ) -> ProbePlan<PairEquijoinColumns> {
        self.0
            .pair_equijoin_columns(candidates, partner, source_shapes)
    }
    fn pair_probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbePlan<PairTarget<'a>>, OperatorFault> {
        self.0
            .pair_probe_target(program, phase, target_id, target_col, driver_rows)
    }
    fn pair_probe_eligibility(
        &self,
        program: &PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbeEligibility, OperatorFault> {
        self.0
            .pair_probe_eligibility(program, phase, target_id, target_col, driver_rows)
    }
}
