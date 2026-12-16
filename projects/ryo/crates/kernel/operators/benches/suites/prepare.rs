//! Prepare shared typed nodes over immutable source shapes.
use super::kernels::SelectGraph;
use ops::compare::types::PlanExpression;
use ops::kernel_prepare::interface::OperatorShapeServicePort;
use ops::operands::types::StepInputs;
use ops::operator_catalog::collections::operators::interface::OperatorBindings;
use ops::operator_catalog::types::{SelectArguments, SelectedRecipe};
use ops::prepare::concepts::binding::interface::BindingServicePort;
use ops::prepare::concepts::demands::interface::DemandsServicePort;
use ops::prepare::concepts::stop_meta::interface::StopMetaServicePort;
use ops::prepare::concepts::subgraph::interface::SubgraphServicePort;
use ops::prepare::types::{StepSummary, StepTest};
use rustc_hash::FxHashMap;

use crate::fixtures::Services;
use crate::fixtures::{Invocation, Oracle};
use crate::tables::{Store, TestTable};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ops::snapshot::types::StopDepsSnapshot::{None, One};
use ryo_operators as ops;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::prepare::types::RuleDemands;
use ryo_operators::prepare::types::{LogicalCapacity, LogicalProgram, SubjectScope};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::{
    compare::types::FunctionItems, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorItems,
    operator_catalog::types::OperatorName, operator_catalog::types::ProjectArguments,
    prepare::interface::PrepareServicePort, prepare::types::Demand, prepare::types::LogicalNode,
    prepare::types::PlanInput, prepare::types::PlanInputList, prepare::types::PreparedProgram,
    prepare::types::StepScope, run::types::NodeTable, snapshot::interface::SnapshotServicePort,
    snapshot::types::PartitionSubgraphSnapshot, snapshot::types::PreparedSnapshot,
    steps::types::PlanNodeId,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::hint;
use std::marker::PhantomData;

/// Time full planner assembly with the supplied kernels.
///
/// Each iteration includes the binding, demand, stop and partition factories and
/// their instrument clones. Earlier measurements predate these four stages and
/// cover a different construction cost.
pub(crate) fn prepare_new(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let kernels = crate::builder::kernels(dictionaries.clone(), Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            crate::builder::planner(
                hint::black_box(kernels.clone()),
                dictionaries.clone(),
                crate::builder::relation_catalog(Off),
                crate::builder::prefix_compiler(dictionaries.clone(), Off),
                Off,
            )
        });
    });
}
/// Construct the kernel service with its comparison service.
pub(crate) fn kernels_new(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let compare =
        ryo_operators::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let select = ops::kernels::concepts::select::factory::new(Off);
    let uniqueness = ops::kernels::concepts::select_uniqueness::factory::new(Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ryo_operators::kernels::factory::new::<Store, _, _, _, _, _, _, _, _, _>(
                &ops::operator_catalog::factory::new(OperatorItems, Off),
                hint::black_box(compare.clone()),
                ryo_operators::compare::concepts::binding::factory::new(Off, dictionaries.clone()),
                Off,
                select.clone(),
                uniqueness.clone(),
                crate::builder::execution(Off, dictionaries.clone()),
            )
        });
    });
}
/// Install a preparation replacement for projection.
pub(crate) fn kernels_with(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(ryo_symbols::factory::new(Off), Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ryo_operators::kernel_prepare::factory::new::<Store, _, _>(
                hint::black_box(kernels.clone()),
                OperatorName::Project,
                kernels.clone(),
                Off,
            )
        });
    });
}
/// Install union preparation after an existing replacement.
pub(crate) fn swapped_with(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(ryo_symbols::factory::new(Off), Off);
    let swapped = ryo_operators::kernel_prepare::factory::new::<Store, _, _>(
        kernels.clone(),
        OperatorName::Project,
        kernels.clone(),
        Off,
    );
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ryo_operators::kernel_prepare::factory::new::<Store, _, _>(
                hint::black_box(swapped.clone()),
                OperatorName::Union,
                kernels.clone(),
                Off,
            )
        });
    });
}
/// Prepare one graph containing the specified number of projection nodes.
pub(crate) fn prepare_program(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let kernels = crate::builder::kernels(dictionaries.clone(), Off);
    let service = crate::builder::planner(
        kernels,
        dictionaries.clone(),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(dictionaries.clone(), Off),
        Off,
    );
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let sources = [PlanInput::Relation(0.into())];
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut graph = LogicalProgram::default();
    builder.input(&mut graph, sources[0], crate::test_operations::schema());
    for _ in 0..size {
        let _node = builder.node(
            &mut graph,
            LogicalNode {
                call: &call,
                inputs: PlanInputList(&sources),
                scope: StepScope::PerFile,
            },
        );
    }
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    bencher.bench_local(|| {
        crate::fixtures::checked(
            service.prepare(hint::black_box(&graph), &[], &mut dictionary),
            "registered graph prepares",
        )
    });
}
/// Bind a single prepared projection repeatedly.
pub(crate) fn kernel_prepare(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let kernels = crate::builder::kernels(dictionaries.clone(), Off);
    let service = crate::builder::planner(
        kernels.clone(),
        dictionaries.clone(),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(dictionaries.clone(), Off),
        Off,
    );
    let schema = crate::test_operations::schema();
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let sources = [PlanInput::Relation(0.into())];
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut graph = LogicalProgram::default();
    builder.input(&mut graph, sources[0], schema.clone());
    let id = builder.node(
        &mut graph,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&sources),
            scope: StepScope::PerFile,
        },
    );
    let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
    let program = crate::fixtures::checked(
        service.prepare(&graph, &[], &mut dictionary),
        "projection prepares",
    );
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            crate::fixtures::checked(
                kernels.prepare(
                    hint::black_box(&program),
                    id,
                    &[&schema],
                    &[],
                    &mut dictionary,
                ),
                "kernel binds",
            )
        });
    });
}

/// Bind the planner before restoring either union replay.
pub(crate) fn planner(
    kit: impl Instruments,
    catalog: impl CatalogServicePort + Sync + 'static,
    dictionaries: impl InternServicePort,
) -> (
    impl PrepareServicePort,
    impl LogicalProgramServicePort,
    Dictionary,
) {
    let dictionary = dictionaries.layer(&FrozenDictionary::default());
    let kernels = crate::builder::kernels(dictionaries.clone(), kit.clone());
    (
        crate::builder::planner(
            kernels,
            dictionaries.clone(),
            catalog,
            crate::builder::prefix_compiler(dictionaries, kit.clone()),
            kit.clone(),
        ),
        ryo_operators::prepare::concepts::logical_program::factory::new(kit),
        dictionary,
    )
}

/// Bind the two original input layouts and check the union output independently.
pub(crate) struct PrepareReplay;
impl<P: PrepareServicePort + 'static, G: LogicalProgramServicePort + 'static>
    ReplayCase<RecordingKit, (P, G, Dictionary)> for PrepareReplay
{
    const OPERATION: OperationId = OperationId::new("prepare-union");
    type Prepared = (P, G, OperatorCall, Vec<Shape>, Dictionary);
    type Expected = Oracle;
    type Output<'a>
        = Result<Shape, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (P, G, Dictionary),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        union_inputs(
            kit,
            capture,
            <Self as ReplayCase<RecordingKit, (P, G, Dictionary)>>::OPERATION,
        )
    }
    fn run((service, builder, call, shapes, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        let mut logical = LogicalProgram::default();
        let sources = shapes
            .iter()
            .enumerate()
            .map(|(i, shape)| {
                let source = PlanInput::Supplied(i.into());
                builder.input(&mut logical, source, shape.clone());
                source
            })
            .collect::<Vec<_>>();
        let node = builder.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(&sources),
                scope: StepScope::PerFile,
            },
        );
        service
            .prepare(&logical, &[], symbols)
            .map(|plan| PreparedNode::from((&plan, node)).shape.clone())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify_shape(expected, actual, checks);
    }
}

/// Plan and row oracle bound to a single replay kit.
type UnionSetup<P, G> =
    Preparation<<PrepareReplay as ReplayCase<RecordingKit, (P, G, Dictionary)>>::Prepared, Oracle>;
/// Restore the same two union schemas for shape and demand checks.
fn union_inputs<P, G>(
    (service, builder, dictionary): (P, G, Dictionary),
    capture: &Capture,
    operation: OperationId,
) -> Result<UnionSetup<P, G>, ReplayError>
where
    P: PrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
{
    let data = crate::fixtures::invocation(capture, false, operation)?;
    Ok(Preparation {
        prepared: (service, builder, data.call, data.shapes, dictionary),
        expected: data.oracle,
    })
}

/// Demand all physical columns in the original two union operands.
pub(crate) struct DemandReplay<const POLICY: bool = false>;
impl<const POLICY: bool, P: PrepareServicePort + 'static, G: LogicalProgramServicePort + 'static>
    ReplayCase<RecordingKit, (P, G, Dictionary)> for DemandReplay<POLICY>
{
    const OPERATION: OperationId = OperationId::new(if POLICY {
        "policy.prepare"
    } else {
        "prepare.collect-demands"
    });
    type Prepared = <PrepareReplay as ReplayCase<RecordingKit, (P, G, Dictionary)>>::Prepared;
    type Expected = Oracle;
    type Output<'a>
        = Result<(PreparedProgram, PlanNodeId), OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: (P, G, Dictionary),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        union_inputs(
            kit,
            capture,
            <Self as ReplayCase<RecordingKit, (P, G, Dictionary)>>::OPERATION,
        )
    }
    fn run((service, builder, call, shapes, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        let mut logical = LogicalProgram::default();
        let inputs = [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())];
        for (source, shape) in inputs.iter().zip(shapes.iter()) {
            builder.input(&mut logical, *source, shape.clone());
        }
        let node = builder.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(&inputs),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut logical, 0.into(), node, 0.into());
        service
            .prepare(&logical, &[], symbols)
            .map(|program| (program, node))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let Ok((program, node)) = actual else {
            checks.check(
                "prepared-union",
                Err(crate::fixtures::err("union preparation failed")),
            );
            return;
        };
        crate::fixtures::verify_shape(
            expected,
            Ok(PreparedNode::from((&program, node)).shape.clone()),
            checks,
        );
        for (name, demands) in [
            ("global-columns", PreparedOverview::from(&program).demands),
            ("rule-columns", RuleDemands::from((&program, 0.into())).0),
        ] {
            let matching = demands.len() == 2
                && demands.iter().enumerate().all(|(input, demand)| {
                    let Demand::Columns(columns) = &demand.demand else {
                        return false;
                    };
                    usize::try_from(u32::from(demand.input)) == Ok(input)
                        && columns
                            .0
                            .iter()
                            .copied()
                            .map(|column| usize::try_from(u32::from(column)))
                            .eq((0..expected.names.len()).map(Ok))
                });
            checks.check(
                name,
                if matching {
                    Ok(())
                } else {
                    Err(crate::fixtures::err(
                        "expected all union columns for both relations in order",
                    ))
                },
            );
        }
    }
}

/// Time capture of the original union and verify the reconstructed graph after its inputs expire.
pub(crate) struct CaptureLogicalReplay;

impl<P: PrepareServicePort + 'static, G: LogicalProgramServicePort + 'static>
    ReplayCase<RecordingKit, (P, G, Dictionary)> for CaptureLogicalReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.capture-logical");
    type Prepared = <PrepareReplay as ReplayCase<RecordingKit, (P, G, Dictionary)>>::Prepared;
    type Expected = Oracle;
    type Output<'a>
        = Result<(PreparedProgram, PlanNodeId), OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: (P, G, Dictionary),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        union_inputs(
            kit,
            capture,
            <Self as ReplayCase<RecordingKit, (P, G, Dictionary)>>::OPERATION,
        )
    }

    fn run((service, builder, call, shapes, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        let (captured, node) = {
            let mut logical = LogicalProgram::default();
            let inputs = [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())];
            builder.reserve_logical(
                &mut logical,
                LogicalCapacity {
                    sources: Count::from(inputs.len()),
                    nodes: Count::from(1_usize),
                    emits: Count::from(1_usize),
                },
            );
            for (source, shape) in inputs.iter().zip(shapes.iter()) {
                builder.input(&mut logical, *source, shape.clone());
            }
            let node = builder.node(
                &mut logical,
                LogicalNode {
                    call,
                    inputs: PlanInputList(&inputs),
                    scope: StepScope::PerFile,
                },
            );
            builder.subject(&mut logical, node, SubjectScope::AdmittedBy(0.into()));
            builder.emit(&mut logical, 0.into(), node, 0.into());
            (builder.capture_logical(&logical), node)
        };
        let lists = builder.borrow_owned_lists(&captured);
        let restored = builder.build_borrowed_logical(&captured, &lists);
        service
            .prepare(&restored, &[], symbols)
            .map(|plan| (plan, node))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let retained = actual.as_ref().is_ok_and(|(program,node)| {
            *node == 0.into()
                && PreparedOverview::from(program).node_count == Count::from(1_usize)
                && matches!(PreparedNode::from((program,*node)).subject_scope,SubjectScope::AdmittedBy(column) if u32::from(column)==0)
        });
        checks.check(
            "restored-subject",
            if retained {
                Ok(())
            } else {
                Err(crate::fixtures::err(
                    "expected one restored node admitted by the first column",
                ))
            },
        );
        <DemandReplay as ReplayCase<RecordingKit, (P, G, Dictionary)>>::verify(
            expected, actual, checks,
        );
    }
}

/// Captured call and production point selected for binding.
pub(crate) trait BindingTarget {
    /// Independently selectable operation.
    const OPERATION: OperationId;
    /// Entry recorded by the owning planner.
    type Observer: Instruments;
    /// The planner can run outside the policy trace.
    type Planner: Instruments;
    /// Select which planner calls belong in this trace.
    fn planner(observer: &Self::Observer) -> Self::Planner;
    /// Construct the recorder before restoring the program.
    fn observer(kit: RecordingKit) -> Self::Observer;
    /// Reconstruct the logical call and its historical table answer.
    fn invocation(capture: &Capture) -> Result<Invocation, ReplayError>;
}
/// Decode the captured project invocation and its independent row answer.
fn projection(capture: &Capture, operation: OperationId) -> Result<Invocation, ReplayError> {
    crate::fixtures::invocation(capture, true, operation)
}
/// Give each preparation entry its own operation, source point and invocation decoder.
macro_rules! target {
    ($case:ident,$op:literal,$point:literal,$restore:path) => {
        #[doc=concat!("Binding target for ",$op,".")]
        pub(crate) struct $case;
        impl BindingTarget for $case {
            const OPERATION: OperationId = OperationId::new($op);
            type Observer = ComponentKit;
            type Planner = ComponentKit;
            fn planner(observer: &ComponentKit) -> ComponentKit {
                observer.clone()
            }
            fn observer(kit: RecordingKit) -> ComponentKit {
                kit.at_point($point)
            }
            fn invocation(capture: &Capture) -> Result<crate::fixtures::Invocation, ReplayError> {
                $restore(capture, Self::OPERATION)
            }
        }
    };
}
target!(
    Graph,
    "prepare.graph",
    "ryo_operators::prepare::concepts::binding::service::build_graph",
    projection
);
target!(
    Project,
    "kernel.bind-project",
    "operators.prepare.project",
    projection
);
target!(
    Selection,
    "kernel.plan-select",
    "ryo_operators::kernels::concepts::select::service::build_selection",
    super::kernels::band_invocation
);
target!(
    Multiplicity,
    "kernel.multiplicity",
    "ryo_operators::kernels::concepts::select_uniqueness::service::select_multiplicity",
    super::kernels::band_invocation
);
target!(
    Candidates,
    "kernel.plan-candidates",
    "ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates",
    super::kernels::band_invocation
);

target!(
    Expressions,
    "compare.bind-select",
    "ryo_operators::compare::concepts::binding::service::bind_select_step",
    super::kernels::band_invocation
);

/// Measure one preparation service and execute the resulting graph to check the recipe.
pub(crate) struct BindingReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(T::Observer, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: BindingTarget,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for BindingReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        OperatorCall,
        Vec<Shape>,
        Vec<TestTable>,
        T::Planner,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let data = T::invocation(capture)?;
        let observer = T::observer(kit);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        Ok(Preparation {
            prepared: (
                data.call,
                data.shapes,
                data.tables,
                T::planner(&observer),
                dictionaries,
                Some(file_tree),
            ),
            expected: data.oracle,
        })
    }
    fn run(
        (call, shapes, tables, kit, dictionaries, slot): &mut Self::Prepared,
    ) -> Self::Output<'_> {
        let file_tree = slot.take().ok_or(OperatorFault::NotRun)?;
        let sources = (0..shapes.len()).map(|ordinal| PlanInput::Supplied(ordinal.into()));
        let mut work = crate::fixtures::restore_bound(
            file_tree,
            dictionaries.clone(),
            call,
            sources,
            shapes,
            tables.clone(),
            kit.clone(),
        )?;
        crate::builder::execute(&mut work)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Check the decisions made when the captured interval join binds and runs.
pub(crate) struct BandPolicies;
impl BindingTarget for BandPolicies {
    const OPERATION: OperationId = OperationId::new("policy.band");
    type Observer = RecordingKit;
    type Planner = Off;
    fn planner(_: &RecordingKit) -> Off {
        Off
    }
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
    fn invocation(capture: &Capture) -> Result<Invocation, ReplayError> {
        super::kernels::band_invocation(capture, Self::OPERATION)
    }
}
/// Select one planner operation over the same captured filter, join and antijoin.
pub(crate) trait SelectionPlanTarget {
    /// The operation selected by the runner.
    const OPERATION: OperationId;
    /// The measured production entry.
    const POINT: &'static str;
    /// The source of the captured single-file node table.
    fn nodes() -> PlanInput<'static>;
    /// Closed subgraphs permitted by this source's file scope.
    fn partitions() -> Vec<PartitionSubgraphSnapshot>;
}
/// Bound node stop dependencies.
pub(crate) struct StopMetadata;
impl SelectionPlanTarget for StopMetadata {
    fn partitions() -> Vec<PartitionSubgraphSnapshot> {
        Vec::new()
    }
    fn nodes() -> PlanInput<'static> {
        PlanInput::Supplied(0.into())
    }
    const OPERATION: OperationId = OperationId::new("prepare.stop-metadata");
    const POINT: &'static str =
        "ryo_operators::prepare::concepts::stop_meta::service::populate_stop_metadata";
}
/// Closed subgraphs reached through join operands.
pub(crate) struct Partitions;
impl SelectionPlanTarget for Partitions {
    fn partitions() -> Vec<PartitionSubgraphSnapshot> {
        // The filter projects id as its first column. Its join partner is a supplied table,
        // so only the filter can receive a file-local probe through the original node id.
        vec![PartitionSubgraphSnapshot {
            target_node: 0.into(),
            target_column: 0.into(),
            entry_id: 0.into(),
            keyed_source: 0.into(),
            keyed_col: 0.into(),
            external_nodes: Vec::new(),
            subgraph_nodes: vec![0.into()],
        }]
    }
    fn nodes() -> PlanInput<'static> {
        PlanInput::Catalog {
            input: 0.into(),
            relation: Relation::SyntaxTree,
            slot: 0.into(),
        }
    }
    const OPERATION: OperationId = OperationId::new("prepare.partitions");
    const POINT: &'static str =
        "ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs";
}
/// Check the prepared graph and its returned rows after measuring the selected planner entry.
pub(crate) struct SelectionPlanReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    S: SnapshotServicePort + 'static,
    F: FnOnce(ComponentKit) -> S,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: SelectionPlanTarget,
> ReplayCase<RecordingKit, ((RecordingKit, Words, (Tree, Bind)), F)> for SelectionPlanReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        SelectGraph,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
        S,
    );
    type Expected = Oracle;
    type Output<'a> = Result<(PreparedSnapshot, NodeTable<TestTable>), OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: ((RecordingKit, Words, (Tree, Bind)), F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let ((kit, dictionaries, (file, bind)), snapshots) = kit;
        let (graph, expected) = SelectGraph::decode(
            capture,
            <Self as ReplayCase<RecordingKit, ((RecordingKit, Words, (Tree, Bind)), F)>>::OPERATION,
        )?;
        let observer = kit.at_point(T::POINT);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        Ok(Preparation {
            prepared: (
                graph,
                observer.clone(),
                dictionaries,
                Some(file_tree),
                snapshots(observer),
            ),
            expected,
        })
    }
    fn run((graph, kit, dictionaries, slot, snapshots): &mut Self::Prepared) -> Self::Output<'_> {
        let file_tree = slot.take().ok_or(OperatorFault::NotRun)?;
        let mut work = graph.bind(file_tree, dictionaries.clone(), kit.clone(), T::nodes())?;
        let snapshot = snapshots.snapshot_prepared(&work.plan);
        crate::builder::execute(&mut work).map(|table| (snapshot, table))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (snapshot, table) = match actual {
            Ok(answer) => answer,
            Err(fault) => return crate::fixtures::verify(expected, Err(fault), checks),
        };
        checks.check(
            "partition-entries",
            if snapshot.partition_subgraphs == T::partitions() {
                Ok(())
            } else {
                Err(crate::fixtures::err(
                    "unexpected partition target, key or boundary",
                ))
            },
        );
        let dependencies = snapshot.nodes.into_iter().map(|node| node.node_stop_deps);
        checks.check(
            "stop-dependencies",
            if dependencies.eq([None, One(0.into()), None]) {
                Ok(())
            } else {
                Err(crate::fixtures::err(
                    "only the join stops on the empty filter",
                ))
            },
        );
        crate::fixtures::verify(expected, Ok(table), checks);
    }
}

/// Record caller-side dispatch without recording the inner implementation twice.
#[derive(Clone)]
struct Stage<T>(T, RecordingKit);
impl OperatorBindings<OperatorCall> for Stage<OperatorItems> {
    fn sources(&self, call: &OperatorCall) -> StepInputs {
        self.0.sources(call)
    }
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
    ) -> Result<SelectedRecipe, OperatorFault> {
        self.1
            .measure_result("operators.plan.bind_item".into(), || {
                self.0.bind_item(call, inputs)
            })
    }
}
/// Track the planner's service calls for the emitted union, including its item binding.
pub(crate) fn observed_plan(
    kit: RecordingKit,
) -> (
    impl PrepareServicePort,
    impl LogicalProgramServicePort,
    Dictionary,
) {
    let words = ryo_symbols::factory::new(Off);
    let dictionary = words.layer(&FrozenDictionary::default());
    let kernels = crate::builder::configured_kernels(
        Stage(OperatorItems, kit.clone()),
        ops::compare::concepts::binding::factory::new(Off, words.clone()),
        Off,
        ops::kernels::concepts::select::factory::new(Off),
        ops::kernels::concepts::select_uniqueness::factory::new(Off),
        crate::builder::execution(Off, words.clone()),
    );
    let planner = ops::prepare::factory::new(
        kernels,
        Stage(
            ops::prepare::concepts::binding::factory::new(
                crate::builder::relation_catalog(Off),
                Off,
            ),
            kit.clone(),
        ),
        Stage(
            ops::prepare::concepts::demands::factory::new(words.clone(), Off),
            kit.clone(),
        ),
        Stage(
            ops::prepare::concepts::stop_meta::factory::new(Off),
            kit.clone(),
        ),
        Stage(ops::prepare::concepts::subgraph::factory::new(Off), kit),
        crate::builder::prefix_compiler(words, Off),
        Off,
    );
    (
        planner,
        ops::prepare::concepts::logical_program::factory::new(Off),
        dictionary,
    )
}
impl<T: BindingServicePort> BindingServicePort for Stage<T> {
    fn build_graph(
        &self,
        shapes: &impl OperatorShapeServicePort<OperatorCall>,
        demands: &impl DemandsServicePort,
        logical: &LogicalProgram<'_>,
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault> {
        self.1
            .measure_result("operators.plan.build_graph".into(), || {
                self.0.build_graph(shapes, demands, logical, symbols)
            })
    }
}
impl<T: DemandsServicePort> DemandsServicePort for Stage<T> {
    fn collect_demands(
        &self,
        graph: &mut PreparedProgram,
        logical: &LogicalProgram<'_>,
        admission_faults: &FxHashMap<PlanNodeId, OperatorFault>,
    ) -> Result<(), OperatorFault> {
        self.1
            .measure_result("operators.plan.collect_demands".into(), || {
                self.0.collect_demands(graph, logical, admission_faults)
            })
    }
    fn tests(
        &self,
        select: &SelectArguments,
        shapes: &[&Shape],
        expr: &PlanExpression,
        symbols: &mut Dictionary,
        output: &mut Vec<StepTest>,
    ) {
        self.0.tests(select, shapes, expr, symbols, output);
    }
    fn describe(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
        output: &Shape,
        scope: StepScope,
        symbols: &mut Dictionary,
    ) -> StepSummary {
        self.1.measure("operators.plan.describe".into(), || {
            self.0.describe(call, inputs, output, scope, symbols)
        })
    }
}
impl<T: StopMetaServicePort> StopMetaServicePort for Stage<T> {
    fn populate_stop_metadata(&self, graph: &mut PreparedProgram) {
        self.1
            .measure("operators.plan.populate_stop_metadata".into(), || {
                self.0.populate_stop_metadata(graph);
            });
    }
}
impl<T: SubgraphServicePort> SubgraphServicePort for Stage<T> {
    fn precompute_partition_subgraphs(&self, program: &mut PreparedProgram) {
        self.1.measure(
            "operators.plan.precompute_partition_subgraphs".into(),
            || self.0.precompute_partition_subgraphs(program),
        );
    }
}
