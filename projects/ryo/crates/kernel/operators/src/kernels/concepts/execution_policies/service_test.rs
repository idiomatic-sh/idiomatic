//! Verify selected policies through actual kernel dispatch.
use super::interface::ExecutionPoliciesServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::axis::schema::TreeDomainCoverage;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::kernels::concepts::axis_plan::interface::AxisPlanServicePort;
use crate::kernels::concepts::execute::interface::{
    ExecuteServicePort, ExecuteSessionServicePort as _,
};
use crate::kernels::concepts::execute::schema::PullRequest;
use crate::kernels::concepts::execution_policies::interface::DispatchPolicies;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::concepts::scan_bindings::interface::{ProbePolicies, TraversalPolicies};
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelServicePort;
use crate::kernels::types::BoundCondition;
use crate::kernels::types::Evaluation;
use crate::kernels::types::SelectionPolicies;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::NullKeyPolicy;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::capture_dictionary;
use crate::operator_catalog::concepts::capture_walk;
use crate::operator_catalog::concepts::occurrence_sink;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::prepare::types_test as prepared;
use crate::run::concepts::native_keyed::interface::NativePartnerProbeServicePort;
use crate::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
use crate::run::concepts::native_probe::interface::NativeProbeServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::writers::interface::WriterSessionServicePort;
use crate::run::service_test as worker_tests;
use crate::run::types::NativeExtent;
use crate::run::types::TestFrame;
use crate::run::types::{PreparedShapeId, WriterSlot};
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::steps::types::RelationInput;
use crate::steps::types::SourceOrdinal;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use rustc_hash::FxHashSet;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;
use std::fmt::{Debug, Formatter, Result as FormatResult};

use crate::compare::types::Scalar;
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::partition_binding::schema::SlotAvailability;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort as _;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::{Producer, StepScope};
use crate::run::concepts::input_reader::interface::InputReaderServicePort as _;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use crate::run::concepts::worker_output::types::WrittenTable;
use crate::run::concepts::writers::interface::{WriterGatherServicePort, WritersServicePort};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Calls;
use crate::run::service_test::ScanRecorder;
use crate::run::types::NodeTable;
use crate::run::types::{FileBuffers, Publication, TableHandle};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use crate::{run_factory, test_operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{CellWord, RowCount};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
mod identity;
mod pairs;

#[derive(Clone)]
struct EmptyNative(Arc<AtomicUsize>, Off);

impl NativeKeyedServicePort for EmptyNative {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &self.1
    }
    type Probe<'a, 'p, D, S, P, R>
        = &'a Self
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
    type PartnerProbe<'a, 'p, 'd, D, S, P, R>
        = &'a Self
    where
        Self: 'a,
        'p: 'a,
        'd: 'a,
        D: 'p,
        S: Tables + 'p + 'd,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
impl<'a, 'p, D, S: Tables, P, R> From<(&'a EmptyNative, &'a mut Evaluation<'p, D, S, P, R>)>
    for &'a EmptyNative
{
    fn from((native, _run): (&'a EmptyNative, &'a mut Evaluation<'p, D, S, P, R>)) -> Self {
        native
    }
}
impl<'a, 'p, 'd, D, S: Tables + 'd, P, R>
    From<(
        &'a EmptyNative,
        &'a mut Evaluation<'p, D, S, P, R>,
        &'a S::Reader<'d>,
    )> for &'a EmptyNative
{
    fn from(
        (native, _run, _driving): (
            &'a EmptyNative,
            &'a mut Evaluation<'p, D, S, P, R>,
            &'a S::Reader<'d>,
        ),
    ) -> Self {
        native
    }
}
impl<S: Tables> NativePartnerProbeServicePort<S> for &EmptyNative {
    fn partner<'t>(
        self,
        _condition: BoundCondition<'_>,
        _partner: SourceOrdinal,
        _slot: &'t OnceCell<S::Table>,
    ) -> Result<NativePartner<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        Ok(NativePartner::Declined)
    }
}
impl<S: Tables> NativeProbeServicePort<S> for &EmptyNative {
    fn select_bucket<'t>(
        self,
        ordinal: SourceOrdinal,
        _condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        assert_eq!(ordinal, 0.into());
        assert!(slot.get().is_none());
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 0);
        Ok(BucketedScan::Empty)
    }
    fn project_keys(
        self,
        _target: PlanNodeId,
        _ordinal: SourceOrdinal,
        _column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<
        crate::run::concepts::native_keyed::schema::KeyProbeResult<S::Table, S::DistinctKeys>,
        OperatorFault,
    > {
        Ok(crate::run::concepts::native_keyed::schema::KeyProbeResult::Declined(keys))
    }
}

#[test]
fn injected_native_probe_can_short_circuit_a_nonempty_select() {
    let baseline = select_using(crate::run::concepts::native_keyed::factory::new(
        Off,
        crate::run::concepts::native_tables::factory::new(
            Off,
            crate::run::concepts::writers::factory::new(Off),
        ),
    ));
    assert!(matches!(baseline, NodeTable::Materialized(_)));
    let calls = Arc::new(AtomicUsize::default());
    let replacement = select_using(EmptyNative(Arc::clone(&calls), Off));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(matches!(replacement, NodeTable::Empty));
}

#[derive(Clone)]
struct RejectAxis {
    expected: AxisPlan,
    kit: Off,
    calls: Arc<AtomicUsize>,
}

impl AxisBindingServicePort for RejectAxis {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &self.kit
    }
    type Plan<'a, S, P>
        = &'a Self
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a;
    type Walk<'scan, 'src, 'extra, S, P, W>
        = &'scan Self
    where
        Self: 'scan,
        'src: 'scan,
        'extra: 'scan,
        S: Tables + 'src + 'extra,
        P: PlanInputsServicePort<S> + 'scan,
        W: RowWriteServicePort + 'scan;
}
impl<'a, P> From<(&'a RejectAxis, &'a P)> for &'a RejectAxis {
    fn from((axis, _): (&'a RejectAxis, &'a P)) -> Self {
        axis
    }
}
impl<'a, R, E, P, W>
    From<(
        &'a RejectAxis,
        &'a R,
        AxisRows<&'a E>,
        AxisRows<E>,
        &'a P,
        &'a mut W,
    )> for &'a RejectAxis
{
    fn from(
        (axis, _, domain, edges, ..): (
            &'a RejectAxis,
            &'a R,
            AxisRows<&'a E>,
            AxisRows<E>,
            &'a P,
            &'a mut W,
        ),
    ) -> Self {
        match axis.expected {
            AxisPlan::Filled => assert!(matches!(
                (domain, edges),
                (AxisRows::Materialized(_), AxisRows::Materialized(_))
            )),
            AxisPlan::Whole(TreeDomainCoverage::Filtered)
            | AxisPlan::Own(TreeDomainCoverage::Filtered) => assert!(matches!(
                (domain, edges),
                (AxisRows::Materialized(_), AxisRows::Native)
            )),
            AxisPlan::Empty
            | AxisPlan::Own(TreeDomainCoverage::Universal)
            | AxisPlan::Whole(TreeDomainCoverage::Universal) => assert!(matches!(
                (domain, edges),
                (AxisRows::Native, AxisRows::Native)
            )),
        }
        axis
    }
}
impl<S: Tables> AxisPlanServicePort<S> for &RejectAxis {
    fn extent(
        &self,
        _program: &PreparedProgram,
        _node: &BoundNode,
    ) -> Result<NativeExtent, OperatorFault> {
        Ok(match self.expected {
            AxisPlan::Empty => panic!("empty inputs must not request an extent"),
            AxisPlan::Filled => NativeExtent::Filled,
            AxisPlan::Whole(_) => NativeExtent::Whole,
            AxisPlan::Own(_) => NativeExtent::Own,
        })
    }
    fn coverage(
        &self,
        _program: &PreparedProgram,
        _node: &BoundNode,
        _args: &AxisArguments,
        _extent: NativeExtent,
    ) -> TreeDomainCoverage {
        match self.expected {
            AxisPlan::Own(coverage) | AxisPlan::Whole(coverage) => coverage,
            AxisPlan::Empty | AxisPlan::Filled => {
                panic!("only native inputs require domain coverage")
            }
        }
    }
}

impl<'scan> AxisServicePort<'scan> for &'scan RejectAxis {
    type Kit = Off;
    fn observer(&self) -> &'scan Off {
        &self.kit
    }
    fn walk(
        self,
        plan: AxisPlan,
        _node: &BoundNode,
        _args: &AxisArguments,
    ) -> Result<(), OperatorFault> {
        assert_eq!(plan, self.expected);
        assert_eq!(self.calls.fetch_add(1, Ordering::Relaxed), 0);
        Err(OperatorFault::InvalidSpan)
    }
    fn run_filled(self, _args: &AxisArguments, _shapes: &[Shape]) -> Result<(), OperatorFault> {
        panic!("axis dispatch skipped the selected walk")
    }
}

#[test]
fn the_selected_hierarchy_controls_axis_dispatch() {
    let normal = execute(
        OperatorName::Axis,
        4,
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        crate::kernels::concepts::axis::factory::new(Off),
    );
    assert!(matches!(normal, Ok(NodeTable::Materialized(_))));
    for expected in [
        AxisPlan::Empty,
        AxisPlan::Own(TreeDomainCoverage::Universal),
        AxisPlan::Whole(TreeDomainCoverage::Filtered),
        AxisPlan::Whole(TreeDomainCoverage::Universal),
        AxisPlan::Own(TreeDomainCoverage::Filtered),
        AxisPlan::Filled,
    ] {
        let calls = Arc::new(AtomicUsize::default());
        let rejected = execute(
            OperatorName::Axis,
            if expected == AxisPlan::Empty { 0 } else { 4 },
            crate::run::concepts::native_keyed::factory::new(
                Off,
                crate::run::concepts::native_tables::factory::new(
                    Off,
                    crate::run::concepts::writers::factory::new(Off),
                ),
            ),
            RejectAxis {
                expected,
                kit: Off,
                calls: Arc::clone(&calls),
            },
        );
        assert!(matches!(rejected, Err(OperatorFault::InvalidSpan)));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

fn select_using(native: impl NativeKeyedServicePort + Clone + Send + Sync) -> NodeTable<TestTable> {
    execute(
        OperatorName::Select,
        3,
        native,
        crate::kernels::concepts::axis::factory::new(Off),
    )
    .unwrap()
}

fn execute(
    kind: OperatorName,
    size: u32,
    native: impl NativeKeyedServicePort + Clone + Send + Sync,
    hierarchy: impl AxisBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    configured(
        kind,
        size,
        native,
        hierarchy,
        crate::kernels::concepts::unary_binding::factory::new(
            Off,
            crate::kernel_fixture::symbols(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                crate::kernels::concepts::graph_read_binding::factory::new(Off),
            ),
            capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
            occurrence_sink::factory::new(Off),
        ),
    )
}

/// Select the implementations for a complete operator dispatch over the same fixture.
pub(crate) fn configured(
    kind: OperatorName,
    size: u32,
    native: impl NativeKeyedServicePort + Clone + Send + Sync,
    hierarchy: impl AxisBindingServicePort + Clone + Send + Sync,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    with_worklist(
        kind,
        size,
        native,
        hierarchy,
        unary,
        run_factory::worklist(Off),
    )
}
/// Exercise a caller-selected worklist through the entire run driver.
pub(crate) fn with_worklist(
    kind: OperatorName,
    size: u32,
    native: impl NativeKeyedServicePort + Clone + Send + Sync,
    hierarchy: impl AxisBindingServicePort + Clone + Send + Sync,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
    worklist: impl WorklistKernelServicePort,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    let paired = run_factory::paired_columns(Off);
    run_configured(
        kind,
        size,
        native,
        crate::kernels::concepts::scan_bindings::factory::new(
            Off,
            TraversalPolicies {
                ordered: crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(Off),
                hierarchy,
                worklist,
            },
            unary,
            paired.clone(),
            crate::kernels::concepts::ordered_sets_binding::factory::new(
                Off,
                paired,
                crate::run::concepts::writers::factory::new(Off),
                crate::operator_catalog::concepts::output_binding::factory::new(
                    Off,
                    BaseWriter::default(),
                    RowsWriter::default(),
                    UnionWriter::default(),
                ),
            ),
            selection_policy(),
            ProbePolicies {
                keyed: crate::kernels::concepts::keyed::factory::new(Off),
                partitions: crate::kernels::concepts::partition_binding::factory::new(
                    Off,
                    crate::run::concepts::writers::factory::new(Off),
                ),
            },
        ),
        crate::run::concepts::writers::factory::new(Off),
    )
}

fn execute_with_bindings(
    kind: OperatorName,
    size: u32,
    native: impl NativeKeyedServicePort + Clone + Send + Sync,
    hierarchy: impl AxisBindingServicePort + Clone + Send + Sync,
    paired: impl PairedBindingServicePort + Clone + Send + Sync,
    sets: impl OrderedSetsBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    let unary = crate::kernels::concepts::unary_binding::factory::new(
        Off,
        crate::kernel_fixture::symbols(Off),
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        crate::kernels::concepts::graph_index_binding::factory::new(
            Off,
            crate::kernels::concepts::graph_read_binding::factory::new(Off),
        ),
        capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
        occurrence_sink::factory::new(Off),
    );
    run_configured(
        kind,
        size,
        native,
        crate::kernels::concepts::scan_bindings::factory::new(
            Off,
            TraversalPolicies {
                ordered: crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(Off),
                hierarchy,
                worklist: run_factory::worklist(Off),
            },
            unary,
            paired,
            sets,
            selection_policy(),
            ProbePolicies {
                keyed: crate::kernels::concepts::keyed::factory::new(Off),
                partitions: crate::kernels::concepts::partition_binding::factory::new(
                    Off,
                    crate::run::concepts::writers::factory::new(Off),
                ),
            },
        ),
        crate::run::concepts::writers::factory::new(Off),
    )
}

/// Execute a workload with these exact scan bindings installed on the worker.
pub(crate) fn run_configured(
    kind: OperatorName,
    size: u32,
    native: impl NativeKeyedServicePort + Clone + Send + Sync,
    scans: impl ScanBindingsServicePort,
    writers: impl WritersServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    let mut work = test_operations::workload(kind, size, Off)?;
    if kind == OperatorName::RenderSyntax {
        let previous = work.context.rendered.insert(
            "expression".to_owned(),
            (0..size).map(|id| Some(format!("expr-{id}"))).collect(),
        );
        assert_eq!(previous, None);
    }
    let policies = super::factory::new(
        Off,
        crate::run::concepts::node_publication::factory::new(
            Off,
            crate::run::concepts::worker_recipe::factory::new(Off, writers.clone()),
        ),
        crate::run::concepts::inputs::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(Off, writers.clone()),
            writers.clone(),
        ),
        native,
        DispatchPolicies {
            execution: crate::kernels::concepts::kernel_execution::factory::new(Off),
            restricted: crate::kernels::concepts::restricted::factory::new(Off),
            paths: crate::kernels::concepts::selection_paths::factory::new(Off),
            seeded: crate::kernels::concepts::seeded_projection::factory::new(Off),
            activation: crate::active_kernel::factory::new(Off),
            order: crate::kernels::concepts::select_order::factory::new(Off),
            standard: crate::kernels::concepts::execute::factory::new(
                Off,
                crate::kernels::concepts::traversal::factory::new(Off),
            ),
        },
        scans,
        writers.clone(),
    );
    let kernels = crate::kernels::factory::new(
        Off,
        crate::kernels::concepts::recipe_binding::factory::new(
            &run_factory::operator_catalog(Off),
            crate::compare::factory::new(run_factory::native_evaluation(&Off), Off),
            crate::compare::concepts::binding::factory::new(
                Off,
                crate::kernel_fixture::symbols(Off),
            ),
            Off,
            SelectionPolicies {
                planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
                access: crate::kernels::concepts::selection_access::factory::new(Off),
            },
            crate::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        policies,
    );
    let functions = kernels.selected_functions().clone();
    let mut driver = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    run_factory::evaluation(functions, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                run_factory::prefix(Off, &work.input.tree),
                &Off,
            ),
            crate::run::concepts::node_publication::factory::new(
                Off,
                crate::run::concepts::worker_recipe::factory::new(Off, writers),
            ),
            crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
            Off,
        ),
        crate::frame_owner::factory::new(
            Store::<false>::default(),
            Off,
            crate::write_policy::factory::new,
        ),
        crate::file_run::factory::new,
    );
    let answer = driver.file()(&mut work.input, &mut work.context).run(&work.plan, work.node);
    let result = answer.map(|()| driver.table(work.node));
    driver.ended();
    result
}

fn selection_policy() -> impl SelectionBindingServicePort + Clone + Send + Sync {
    crate::kernels::concepts::selection_scan::factory::new(
        Off,
        crate::kernels::concepts::band::factory::new(Off),
        crate::kernels::concepts::band_paths::factory::new(Off),
        crate::operator_catalog::concepts::candidate_cursor::factory::new(Off),
        crate::kernels::concepts::flat_eval::factory::new(Off),
    )
}

fn policies(
    native: impl NativeKeyedServicePort + Clone + Send + Sync,
    hierarchy: impl AxisBindingServicePort + Clone + Send + Sync,
    selection: impl SelectionBindingServicePort + Clone + Send + Sync,
    grouping: impl RowGroupsServicePort + ProjectionBinding + Clone + Send + Sync,
) -> impl ExecutionPoliciesServicePort {
    let paired = run_factory::paired_columns(Off);
    super::factory::new(
        Off,
        crate::run::concepts::node_publication::factory::new(
            Off,
            crate::run::concepts::worker_recipe::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        crate::run::concepts::inputs::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
            crate::run::concepts::writers::factory::new(Off),
        ),
        native,
        DispatchPolicies {
            execution: crate::kernels::concepts::kernel_execution::factory::new(Off),
            restricted: crate::kernels::concepts::restricted::factory::new(Off),
            paths: crate::kernels::concepts::selection_paths::factory::new(Off),
            seeded: crate::kernels::concepts::seeded_projection::factory::new(Off),
            activation: crate::active_kernel::factory::new(Off),
            order: crate::kernels::concepts::select_order::factory::new(Off),
            standard: crate::kernels::concepts::execute::factory::new(
                Off,
                crate::kernels::concepts::traversal::factory::new(Off),
            ),
        },
        crate::kernels::concepts::scan_bindings::factory::new(
            Off,
            TraversalPolicies {
                ordered: crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(Off),
                hierarchy,
                worklist: run_factory::worklist(Off),
            },
            crate::kernels::concepts::unary_binding::factory::new(
                Off,
                crate::kernel_fixture::symbols(Off),
                grouping,
                crate::kernels::concepts::graph_index_binding::factory::new(
                    Off,
                    crate::kernels::concepts::graph_read_binding::factory::new(Off),
                ),
                capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
                occurrence_sink::factory::new(Off),
            ),
            paired.clone(),
            crate::kernels::concepts::ordered_sets_binding::factory::new(
                Off,
                paired,
                crate::run::concepts::writers::factory::new(Off),
                crate::operator_catalog::concepts::output_binding::factory::new(
                    Off,
                    BaseWriter::default(),
                    RowsWriter::default(),
                    UnionWriter::default(),
                ),
            ),
            selection,
            ProbePolicies {
                keyed: crate::kernels::concepts::keyed::factory::new(Off),
                partitions: crate::kernels::concepts::partition_binding::factory::new(
                    Off,
                    crate::run::concepts::writers::factory::new(Off),
                ),
            },
        ),
        crate::run::concepts::writers::factory::new(Off),
    )
}

mod selection;

#[derive(Clone)]
struct CountingOutputs<W> {
    sessions: Arc<AtomicUsize>,
    inner: W,
    calls: Arc<AtomicUsize>,
}

impl<W> Debug for CountingOutputs<W> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.debug_struct("CountingOutputs")
            .field("sessions", &self.sessions)
            .field("calls", &self.calls)
            .finish_non_exhaustive()
    }
}

impl<W> PartialEq<Loans> for CountingOutputs<W> {
    fn eq(&self, other: &Loans) -> bool {
        self.calls.load(Ordering::Relaxed) == other.0
    }
}

impl<W: WritersServicePort> WritersServicePort for CountingOutputs<W> {
    type Kit = W::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.observer()
    }
    type Session<'a, S>
        = CountedOutput<W::Session<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
    type Gather<'a, 'r, S>
        = CountedOutput<W::Gather<'a, 'r, S>>
    where
        Self: 'a,
        S: Tables + 'a + 'r,
        'r: 'a;
    type Writer<'a, S>
        = CountedOutput<W::Writer<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
}

struct CountedOutput<T>(T);

impl<'a, W: WritersServicePort, S: Tables>
    From<(&'a CountingOutputs<W>, FrameLoan<&'a mut FileBuffers<S>>)>
    for CountedOutput<W::Session<'a, S>>
{
    fn from((binding, frame): (&'a CountingOutputs<W>, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        let _prior = binding.sessions.fetch_add(1, Ordering::Relaxed);
        Self(W::Session::from((&binding.inner, frame)))
    }
}
impl<'a, 'r, W: WritersServicePort, S: Tables + 'r>
    From<(
        &'a CountingOutputs<W>,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a S::Reader<'r>,
    )> for CountedOutput<W::Gather<'a, 'r, S>>
{
    fn from(
        (binding, frame, reader): (
            &'a CountingOutputs<W>,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a S::Reader<'r>,
        ),
    ) -> Self {
        let _prior = binding.sessions.fetch_add(1, Ordering::Relaxed);
        Self(W::Gather::from((&binding.inner, frame, reader)))
    }
}
impl<S: Tables, T: WriterSessionServicePort<S>> WriterSessionServicePort<S> for CountedOutput<T> {
    fn writer(self, node: PlanNodeId, room: RowCount) -> Result<S::Writer, OperatorFault> {
        self.0.writer(node, room)
    }
    fn temporary_writer(
        &mut self,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<S::Writer, OperatorFault> {
        self.0.temporary_writer(slot, shape, room)
    }
    fn empty_source(&mut self, node: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault> {
        self.0.empty_source(node, shape)
    }
    fn ensure_output_slot(&mut self, writer: WriterSlot, shape: &Shape) -> PreparedShapeId {
        self.0.ensure_output_slot(writer, shape)
    }
    fn prepared_shape(&self, node: PlanNodeId) -> Result<PreparedShapeId, OperatorFault> {
        self.0.prepared_shape(node)
    }
}
impl<S: Tables, T: WriterGatherServicePort<S>> WriterGatherServicePort<S> for CountedOutput<T> {
    fn gather_keys(
        &mut self,
        shape: &Shape,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<S::Table, OperatorFault> {
        self.0.gather_keys(shape, column, keys)
    }
    fn gather_keys_ordered(
        &mut self,
        shape: &Shape,
        column: ColumnNumber,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<S::Table, OperatorFault> {
        self.0.gather_keys_ordered(shape, column, keys, policy)
    }
}
impl<'a, W: WritersServicePort, S: Tables>
    From<(&'a CountingOutputs<W>, &'a mut S, &'a S::Prepared, RowCount)>
    for CountedOutput<W::Writer<'a, S>>
{
    fn from(
        (policy, store, shape, room): (
            &'a CountingOutputs<W>,
            &'a mut S,
            &'a S::Prepared,
            RowCount,
        ),
    ) -> Self {
        let _previous = policy.calls.fetch_add(1, Ordering::Relaxed);
        Self(W::Writer::from((&policy.inner, store, shape, room)))
    }
}

impl<T: WorkerOutputServicePort> WorkerOutputServicePort for CountedOutput<T> {
    type Table = T::Table;
    fn finish_lazy(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<WrittenTable<Self::Table>, OperatorFault> {
        self.0.finish_lazy(outcome)
    }
    fn finish_lazy_table(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault> {
        self.0.finish_lazy_table(outcome)
    }
}

impl<T: ProjectionWriterServicePort> ProjectionWriterServicePort for CountedOutput<T> {
    type Sink = T::Sink;
    fn projection(&mut self) -> &mut Self::Sink {
        self.0.projection()
    }
}
impl<T: RowWriteServicePort> RowWriteServicePort for CountedOutput<T> {
    fn row(&mut self, cells: &[CellWord]) {
        self.0.row(cells);
    }
    fn project_row(
        &mut self,
        row: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) {
        RowWriteServicePort::project_row(&mut self.0, row);
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        RowWriteServicePort::append(&mut self.0, columns, rows);
    }
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        RowWriteServicePort::gather(&mut self.0, columns, rows);
    }
}

#[test]
fn projection_and_selection_use_the_injected_output_policy() {
    let policies = run_factory::execution(Off, crate::kernel_fixture::symbols(Off));
    let calls = Arc::new(AtomicUsize::new(0));
    let writers = CountingOutputs {
        sessions: Arc::default(),
        inner: crate::run::concepts::writers::factory::new(Off),
        calls: Arc::clone(&calls),
    };
    for kind in [OperatorName::Project, OperatorName::Select] {
        let mut work = test_operations::workload(kind, 3, Off).unwrap();
        let NodeTable::Materialized(expected) = run_factory::execute(&mut work).unwrap() else {
            panic!("expected a materialized baseline")
        };
        let before = calls.load(Ordering::Relaxed);
        let prepared = writers.sessions.load(Ordering::Relaxed);
        let NodeTable::Materialized(actual) = run_configured(
            kind,
            3,
            crate::run::concepts::native_keyed::factory::new(
                Off,
                crate::run::concepts::native_tables::factory::new(Off, writers.clone()),
            ),
            policies.scans().clone(),
            writers.clone(),
        )
        .unwrap() else {
            panic!("expected a materialized output")
        };
        assert_eq!(actual.rows_as_words(), expected.rows_as_words());
        if kind == OperatorName::Project {
            assert_eq!(actual.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
        }
        // The selected recipe writer must have prepared the new frame.
        assert!(writers.sessions.load(Ordering::Relaxed) > prepared);
        assert_eq!(calls.load(Ordering::Relaxed), before + 1);
    }
}

#[test]
fn counted_outputs_preserve_the_writer_contract_and_count_every_loan() {
    let writers = CountingOutputs {
        sessions: Arc::default(),
        inner: crate::run::concepts::writers::factory::new(Off),
        calls: Arc::new(AtomicUsize::new(0)),
    };
    crate::run::concepts::writers::service_test::check(&writers);
    // Seven lazy probes and two sets of empty, populated and refused outputs.
    assert_eq!(writers.calls.load(Ordering::Relaxed), 13);
    crate::run::concepts::writers::service_test::physical::test::check(&writers);
    // The physical publications add an empty control, four writes, four refusals and a retry.
    assert_eq!(writers.calls.load(Ordering::Relaxed), 23);
    assert_eq!(writers.sessions.load(Ordering::Relaxed), 2);
    let mut frame = FileBuffers::from(Store::<false>::default());
    let shape = crate::test_dispatch::numeric_shape(1);
    let node = PlanNodeId::from(2);
    let mut session = crate::run::concepts::writers::service_test::session(&writers, &mut frame);
    assert_eq!(session.prepared_shape(node), Err(OperatorFault::NotRun));
    let slot = session.ensure_output_slot(WriterSlot::Output(node), &shape);
    assert_eq!(slot, PreparedShapeId(0));
    assert_eq!(session.prepared_shape(node), Ok(PreparedShapeId(0)));
    assert_eq!(writers.sessions.load(Ordering::Relaxed), 3);
    assert_eq!(writers.calls.load(Ordering::Relaxed), 23);

    crate::run::concepts::writers::service_test::check_prepared(&writers);
    // Each of the two stores takes four preparation, four gather and eight publication loans.
    assert_eq!(
        writers.sessions.load(Ordering::Relaxed),
        3 + 2 * (4 + 4 + 8)
    );
    assert_eq!(writers.calls.load(Ordering::Relaxed), 23);
}

/// Prefer probing the left input when the caller gives no preference.
#[derive(Clone)]
struct LeftDefault<O> {
    inner: O,
    calls: Arc<AtomicUsize>,
}

impl<O: SelectOrderServicePort> SelectOrderServicePort for LeftDefault<O> {
    fn partner_ordinal(&self, probe: &ProbeMark) -> SourceOrdinal {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        match probe {
            ProbeMark::Unmarked => 0.into(),
            ProbeMark::Probed(_) | ProbeMark::Filtered(_) => self.inner.partner_ordinal(probe),
        }
    }
    fn kept_ordinal(&self, partner: SourceOrdinal) -> SourceOrdinal {
        self.inner.kept_ordinal(partner)
    }
    fn order_pair_readers<R>(&self, partner: SourceOrdinal, kept: R, matched: R) -> [R; 2] {
        self.inner.order_pair_readers(partner, kept, matched)
    }
    fn choose_pair_partner(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
        condition: BoundCondition<'_>,
        probe: &ProbeMark,
    ) -> SourceOrdinal {
        let preference = ProbeMark::Probed(self.partner_ordinal(probe));
        self.inner
            .choose_pair_partner(program, node, fills, condition, &preference)
    }
    fn choose_paired_first(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
    ) -> SourceOrdinal {
        self.inner.choose_paired_first(program, node, fills)
    }
}

#[test]
fn selected_order_changes_the_default_and_respects_explicit_probe_sides() {
    let calls = Arc::new(AtomicUsize::default());
    let inner = crate::kernels::concepts::select_order::factory::new(Off);
    assert_eq!(
        inner.partner_ordinal(&ProbeMark::Unmarked),
        SourceOrdinal::from(1)
    );
    let evaluation = Recorder::default();
    let inputs = Recorder::default();
    let scanning = Recorder::default();
    let native = Recorder::default();
    let writing = Recorder::default();
    let outputs = Arc::new(AtomicUsize::default());
    let scans = run_factory::execution(
        ScanRecorder {
            scope: "scanning",
            events: scanning.clone(),
        },
        crate::kernel_fixture::symbols(Off),
    );
    check(&super::factory::new(
        Off,
        crate::run::concepts::node_publication::factory::new(
            evaluation.clone(),
            crate::run::concepts::worker_recipe::factory::new(
                evaluation.clone(),
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        crate::run::concepts::inputs::factory::new(
            inputs.clone(),
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
            crate::run::concepts::writers::factory::new(Off),
        ),
        crate::run::concepts::native_keyed::factory::new(
            native.clone(),
            crate::run::concepts::native_tables::factory::new(
                Off,
                crate::run::concepts::writers::factory::new(Off),
            ),
        ),
        DispatchPolicies {
            execution: crate::kernels::concepts::kernel_execution::factory::new(Off),
            restricted: crate::kernels::concepts::restricted::factory::new(Off),
            paths: crate::kernels::concepts::selection_paths::factory::new(Off),
            seeded: crate::kernels::concepts::seeded_projection::factory::new(Off),
            activation: crate::active_kernel::factory::new(Off),
            order: LeftDefault {
                inner,
                calls: Arc::clone(&calls),
            },
            standard: TracePolicy {
                inner: crate::kernels::concepts::execute::factory::new(
                    Off,
                    crate::kernels::concepts::traversal::factory::new(Off),
                ),
                calls: Arc::default(),
                limit: 1,
            },
        },
        TracePolicy {
            inner: scans.scans().clone(),
            calls: Arc::default(),
            limit: 2,
        },
        CountingOutputs {
            sessions: Arc::default(),
            inner: crate::run::concepts::writers::factory::new(writing.clone()),
            calls: Arc::clone(&outputs),
        },
    ));
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    assert_eq!(outputs.load(Ordering::Relaxed), 2);
    assert_eq!(
        writing,
        Calls(
            "ryo_operators::run::concepts::writers::service::finish_lazy",
            1
        )
    );
    let id = thread::current().id();
    assert_eq!(
        evaluation.snapshot().unwrap().threads[&id].points["ryo_operators::run::service::install"]
            .calls,
        1
    );
    let buckets = native.snapshot().unwrap();
    let bucket = &buckets.threads[&id].points["ryo_operators::run::concepts::native_keyed::service::select_bucket"];
    assert_eq!(bucket.calls, 1);
    assert_eq!(bucket.outcomes["Declined"], 1);
    let reading = inputs.snapshot().unwrap();
    let point = &reading.threads[&id].points["ryo_operators::run::concepts::inputs::service::resolve_input"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
    let probes = scanning.snapshot().unwrap();
    let slots = &probes.threads[&id].points["ryo_operators::kernels::concepts::partition_binding::service::slots"];
    assert_eq!(slots.calls, 2);
}

fn availability<B>(binding: &B, buffers: &FileBuffers<Store>, node: PlanNodeId) -> SlotAvailability
where
    B: PartitionBindingServicePort,
{
    B::Probe::from((binding, buffers)).slots(&[node])
}

fn check_first_pull<S, D, P, R>(service: &S, run: &mut Evaluation<'_, D, Store, P, R>)
where
    S: ExecutionPoliciesServicePort,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let node = &run.program.as_ref().nodes[NodeAddress::from(run.node).0];
    let mut step = <S::Standard as ExecuteServicePort>::Session::from((
        service.standard_dispatch().step_policy(),
        service,
        run,
        None,
        [None; 3],
    ));
    assert_eq!(
        step.next_pull(AxisPlan::Empty, node),
        Ok(PullRequest::Primary(0.into()))
    );
}

fn write_pair<W>(writers: &W, store: &mut Store, shape: &Shape) -> TestTable
where
    W: WritersServicePort,
{
    let mut writer = W::Writer::from((writers, store, shape, 2.into()));
    writer.row(&[13.into(), 17.into()]);
    writer.row(&[23.into(), 29.into()]);
    writer.finish_lazy_table(Ok(())).unwrap()
}

fn check_writers<S>(service: &S, store: &mut Store, finish: &'static str) -> TestTable
where
    S: ExecutionPoliciesServicePort,
    S::Writers: WritersServicePort<Kit = Recorder> + PartialEq<Loans> + Debug,
{
    let shape = crate::test_dispatch::numeric_shape(2);
    assert_eq!(service.writers(), &Loans(0));
    let empty = <S::Writers as WritersServicePort>::Writer::from((
        service.writers(),
        &mut *store,
        &shape,
        2.into(),
    ));
    assert!(matches!(empty.finish_lazy(Ok(())), Ok(WrittenTable::Empty)));
    assert_eq!(service.writers().observer(), &Calls(finish, 1));
    let table = write_pair(service.writers(), store, &shape);
    assert_eq!(table.rows_as_words(), [[13, 17], [23, 29]]);
    assert_eq!(service.writers(), &Loans(2));
    table
}

fn check<S>(service: &S)
where
    S: ExecutionPoliciesServicePort,
    S::Evaluator: ObservationServicePort<Kit = Recorder>,
    S::Resolver: InputsServicePort<Kit = Recorder>,
    S::Native: NativeKeyedServicePort<Kit = Recorder>,
    S::Standard: PartialEq<Loans> + Debug,
    S::Scans: PartialEq<Loans> + Debug,
    S::Writers: WritersServicePort<Kit = Recorder> + PartialEq<Loans> + Debug,
{
    let install = "ryo_operators::run::service::install";
    let resolve = "ryo_operators::run::concepts::inputs::service::resolve_input";
    let probe = "ryo_operators::run::concepts::native_keyed::service::select_bucket";
    let finish = "ryo_operators::run::concepts::writers::service::finish_lazy";
    assert_eq!(service.resolver().observer(), &Calls(resolve, 0));
    assert_eq!(service.native().observer(), &Calls(probe, 0));
    assert_eq!(service.writers().observer(), &Calls(finish, 0));
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    prepared::edit_graph(&mut work.plan).nodes[NodeAddress::from(work.node).0].producers[0] =
        Producer::Supplied(0.into());
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut run = Evaluation {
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
    assert_eq!(service.standard_dispatch(), &Loans(0));
    check_first_pull(service, &mut run);
    assert_eq!(service.standard_dispatch(), &Loans(1));
    let slot = OnceCell::new();
    assert!(matches!(
        <S::Resolver as InputsServicePort>::Reader::from((service.resolver(), &mut run))
            .resolve_input(work.node, 1.into(), &slot),
        Err(OperatorFault::MissingInput)
    ));
    assert!(matches!(
        <S::Resolver as InputsServicePort>::Reader::from((service.resolver(), &mut run))
            .resolve_input(work.node, 0.into(), &slot),
        Ok(ResolvedInput::Ready(_))
    ));
    assert_eq!(service.resolver().observer(), &Calls(resolve, 2));
    assert_eq!(u64::from(run.rows_in), 2);
    let condition = Scalar::Value(CellKind::Flag, 1_u64.into());
    assert!(matches!(
        <S::Native as NativeKeyedServicePort>::Probe::from((service.native(), &mut run))
            .select_bucket(0.into(), (&condition).into(), &OnceCell::new()),
        Ok(BucketedScan::Declined)
    ));

    assert_eq!(service.native().observer(), &Calls(probe, 1));
    let table = check_writers(service, &mut run.buffers.store, finish);
    assert_eq!(service.scans(), &Loans(0));
    let publication = Publication(NodeTable::Materialized(TableHandle::Owned(table)));
    assert_eq!(
        availability(service.scans().partitions(), run.buffers, work.node),
        SlotAvailability::Vacant
    );
    assert_eq!(service.evaluator().operation_observer(), &Calls(install, 0));
    worker_tests::publisher(service.evaluator(), run.buffers).install(
        work.node,
        publication,
        StepScope::PerFile,
    );
    assert_eq!(
        availability(service.scans().partitions(), run.buffers, work.node),
        SlotAvailability::Occupied
    );
    assert_eq!(service.scans(), &Loans(2));
    assert_eq!(service.evaluator().operation_observer(), &Calls(install, 1));
    let NodeTable::Materialized(result) = work.worker.table(work.node) else {
        panic!("expected the installed rows")
    };
    assert_eq!(result.rows_as_words(), [[13, 17], [23, 29]]);
    assert_eq!(
        service
            .order()
            .partner_ordinal(&ProbeMark::Probed(0.into())),
        SourceOrdinal::from(0)
    );
    assert_eq!(
        service
            .order()
            .partner_ordinal(&ProbeMark::Probed(1.into())),
        SourceOrdinal::from(1)
    );
    check_reader_order(service.order());
}

fn check_reader_order(order: &impl SelectOrderServicePort) {
    assert_eq!(
        order.order_pair_readers(0.into(), "left", "right"),
        ["right", "left"]
    );
    assert_eq!(
        order.order_pair_readers(1.into(), "left", "right"),
        ["left", "right"]
    );
    let partner = order.partner_ordinal(&ProbeMark::Unmarked);
    assert_eq!(partner, SourceOrdinal::from(0));
    assert_eq!(order.kept_ordinal(partner), SourceOrdinal::from(1));
    assert_eq!(
        order.order_pair_readers(partner, [11_u64, 13], [17_u64, 19]),
        [[17_u64, 19], [11_u64, 13]]
    );
}

/// The expected number of policy borrows on a selected worker.
#[derive(Debug)]
pub(crate) struct Loans(pub(crate) usize);

/// Track policy borrows across worker clones while preserving the actual sessions.
#[derive(Clone)]
pub(crate) struct TracePolicy<B> {
    /// Binding supplied by the worker factory.
    pub(crate) inner: B,
    /// Borrow counter shared by this policy's clones.
    pub(crate) calls: Arc<AtomicUsize>,
    /// Refuse an extra loan before it can affect the session.
    pub(crate) limit: usize,
}

impl<B> Debug for TracePolicy<B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        f.debug_struct("TracePolicy")
            .field("calls", &self.calls)
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

impl<B> PartialEq<Loans> for TracePolicy<B> {
    fn eq(&self, other: &Loans) -> bool {
        self.calls.load(Ordering::Relaxed) == other.0
    }
}

impl<B: ExecuteServicePort> ExecuteServicePort for TracePolicy<B> {
    type Policy<'a>
        = B::Policy<'a>
    where
        Self: 'a;
    fn step_policy(&self) -> Self::Policy<'_> {
        assert!(self.calls.fetch_add(1, Ordering::Relaxed) < self.limit);
        self.inner.step_policy()
    }
    type Session<'a, 'p, 'r, 'frame, T, D, S, P, R>
        = B::Session<'a, 'p, 'r, 'frame, T, D, S, P, R>
    where
        Self: 'a,
        'frame: 'a,
        T: PhysicalBindingsServicePort + 'a,
        D: 'frame,
        S: Tables + 'frame + 'p + 'r,
        'p: 'a,
        'r: 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

impl<B: ScanBindingsServicePort> ScanBindingsServicePort for TracePolicy<B> {
    type Axis = B::Axis;
    fn hierarchy(&self) -> &Self::Axis {
        self.inner.hierarchy()
    }
    type Unary = B::Unary;
    fn single_source(&self) -> &Self::Unary {
        self.inner.single_source()
    }
    type Paired = B::Paired;
    fn paired_columns(&self) -> &Self::Paired {
        self.inner.paired_columns()
    }
    type Sets = B::Sets;
    fn sets(&self) -> &Self::Sets {
        self.inner.sets()
    }
    type Selection = B::Selection;
    fn selection(&self) -> &Self::Selection {
        self.inner.selection()
    }
    type Keyed = B::Keyed;
    fn keyed(&self) -> &Self::Keyed {
        self.inner.keyed()
    }
    type Partitions = B::Partitions;
    fn partitions(&self) -> &Self::Partitions {
        assert!(self.calls.fetch_add(1, Ordering::Relaxed) < self.limit);
        self.inner.partitions()
    }
    type Ordered = B::Ordered;
    fn ordered(&self) -> &Self::Ordered {
        self.inner.ordered()
    }
    type Worklist = B::Worklist;
    fn worklist(&self) -> &Self::Worklist {
        self.inner.worklist()
    }
}

impl<B: ObservationServicePort> ObservationServicePort for TracePolicy<B> {
    type Kit = B::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.inner.operation_observer()
    }
}

impl<B: PairedBindingServicePort> PairedBindingServicePort for TracePolicy<B> {
    type PairKit = B::PairKit;
    type Matcher = <B as PairedBindingServicePort>::Matcher;
    type Policy = <B as PairedBindingServicePort>::Policy;
    fn pair_policy(&self) -> &Self::Policy {
        assert!(self.calls.fetch_add(1, Ordering::Relaxed) < self.limit);
        self.inner.pair_policy()
    }
    type Pair<'a, L, R, W, const N: usize>
        = <B as PairedBindingServicePort>::Pair<'a, L, R, W, N>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + 'a;
}

impl<B: OrderedSetsBindingServicePort> OrderedSetsBindingServicePort for TracePolicy<B> {
    type Outputs = B::Outputs;
    fn outputs(&self) -> &Self::Outputs {
        self.inner.outputs()
    }
    type Policy = B::Policy;
    fn set_policy(&self) -> &Self::Policy {
        assert!(self.calls.fetch_add(1, Ordering::Relaxed) < self.limit);
        self.inner.set_policy()
    }
    type Session<'scan, 'frame, D, S, P, R>
        = B::Session<'scan, 'frame, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type PairSession<'scan, 'frame, 'l, 'r, D, S, P, R>
        = B::PairSession<'scan, 'frame, 'l, 'r, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        'r: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l + 'r,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type AlignedSession<'scan, 'frame, 'a, D, S, P, R>
        = B::AlignedSession<'scan, 'frame, 'a, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        'a: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type AntiOwnedSession<'scan, 'frame, 'l, D, S, P, R>
        = B::AntiOwnedSession<'scan, 'frame, 'l, D, S, P, R>
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type UnionSession<'scan, 'frame, 'table, D, S, P, R>
        = B::UnionSession<'scan, 'frame, 'table, D, S, P, R>
    where
        Self: 'scan,
        'table: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'table,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

impl<B: WorklistKernelServicePort> WorklistKernelServicePort for TracePolicy<B> {
    type Policy = B::Policy;
    fn propagation_policy(&self) -> &Self::Policy {
        assert!(self.calls.fetch_add(1, Ordering::Relaxed) < self.limit);
        self.inner.propagation_policy()
    }
    type Session<'a, C, K>
        = B::Session<'a, C, K>
    where
        Self: 'a,
        C: PairedColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
        K: TableColumnsServicePort + 'a;
}
