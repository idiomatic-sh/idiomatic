//! Prepare shared typed nodes over immutable source shapes.
use divan::Bencher;
use instrumentation::Off;
use ryo_operators::{self as ops, KernelPrepare as _, Prepare as _};
use ryo_symbols::intern::interface::InternServicePort as _;
use std::hint::black_box;

/// Construct the planner with the supplied kernels.
pub(crate) fn prepare_new(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let kernels = crate::builder::kernels(dictionaries.clone(), Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ops::PrepareService::new(black_box(kernels.clone()), dictionaries.clone(), Off)
        });
    });
}
/// Construct the kernel service with its comparison service.
pub(crate) fn kernels_new(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let compare = ops::CompareService::new(ryo_operators::FunctionItems::all(), Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ops::KernelsService::new(
                &ryo_operators::OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    Off,
                ),
                black_box(compare.clone()),
                dictionaries.clone(),
                Off,
            )
        });
    });
}
/// Install a preparation replacement for projection.
pub(crate) fn kernels_with(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(ryo_symbols::factory::new(Off), Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            black_box(kernels.clone()).with(ops::OperatorName::Project, kernels.clone())
        });
    });
}
/// Install union preparation after an existing replacement.
pub(crate) fn swapped_with(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = crate::builder::kernels(ryo_symbols::factory::new(Off), Off);
    let swapped = kernels
        .clone()
        .with(ops::OperatorName::Project, kernels.clone());
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            ops::kernels::service::with(
                black_box(swapped.clone()),
                ops::OperatorName::Union,
                kernels.clone(),
            )
        });
    });
}
/// Prepare one graph containing the specified number of projection nodes.
pub(crate) fn prepare_program(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let kernels = crate::builder::kernels(dictionaries.clone(), Off);
    let service = ops::PrepareService::new(kernels, dictionaries.clone(), Off);
    let call = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let sources = [ops::PlanInput::Relation(0.into())];
    let mut graph = ops::prepare::service::logical_program();
    ops::prepare::service::input(&mut graph, sources[0], crate::test_operations::schema());
    for _ in 0..size {
        let _node = ops::prepare::service::node(
            &mut graph,
            ops::LogicalNode {
                call: &call,
                inputs: ops::PlanInputList(&sources),
                scope: ops::StepScope::PerFile,
            },
        );
    }
    let mut dictionary =
        dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    bencher.bench_local(|| {
        crate::fixtures::checked(
            service.prepare(black_box(&graph), &[], &mut dictionary),
            "registered graph prepares",
        )
    });
}
/// Bind a single prepared projection repeatedly.
pub(crate) fn kernel_prepare(bencher: Bencher<'_, '_>, size: u32) {
    let dictionaries = ryo_symbols::factory::new(Off);
    let kernels = crate::builder::kernels(dictionaries.clone(), Off);
    let service = ops::PrepareService::new(kernels.clone(), dictionaries.clone(), Off);
    let schema = crate::test_operations::schema();
    let call = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let sources = [ops::PlanInput::Relation(0.into())];
    let mut graph = ops::prepare::service::logical_program();
    ops::prepare::service::input(&mut graph, sources[0], schema.clone());
    let id = ops::prepare::service::node(
        &mut graph,
        ops::LogicalNode {
            call: &call,
            inputs: ops::PlanInputList(&sources),
            scope: ops::StepScope::PerFile,
        },
    );
    let mut dictionary =
        dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let program = crate::fixtures::checked(
        service.prepare(&graph, &[], &mut dictionary),
        "projection prepares",
    );
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            crate::fixtures::checked(
                kernels.prepare(black_box(&program), id, &[&schema], &[], &mut dictionary),
                "kernel binds",
            )
        });
    });
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Bind the two original input layouts and check the union output independently.
pub(crate) struct PrepareReplay;
impl<Words: ryo_symbols::intern::interface::InternServicePort, I: Instruments>
    ReplayCase<I, (I, Words)> for PrepareReplay
{
    const OPERATION: OperationId = OperationId::new("prepare-union");
    type Prepared = (
        ops::PrepareService<ops::KernelsService<ops::CompareService<I>, I, Words>, I, Words>,
        ops::OperatorCall,
        Vec<ryo_table::table::schema::Shape>,
        ryo_symbols::intern::types::Dictionary,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<ryo_table::table::schema::Shape, ops::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries) = kit;
        union_inputs(
            dictionaries.clone(),
            capture,
            kit,
            <Self as ReplayCase<I, (I, Words)>>::OPERATION,
        )
    }
    fn run((service, call, shapes, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        let mut logical = ops::prepare::service::logical_program();
        let sources = shapes
            .iter()
            .enumerate()
            .map(|(i, shape)| {
                let source = ops::PlanInput::Supplied(i.into());
                ops::prepare::service::input(&mut logical, source, shape.clone());
                source
            })
            .collect::<Vec<_>>();
        let node = ops::prepare::service::node(
            &mut logical,
            ops::LogicalNode {
                call,
                inputs: ops::PlanInputList(&sources),
                scope: ops::StepScope::PerFile,
            },
        );
        service
            .prepare(&logical, &[], symbols)
            .map(|plan| ops::prepare::service::shape(&plan, node).clone())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify_shape(expected, actual, checks);
    }
}

/// Plan and row oracle bound to a single replay kit.
type UnionSetup<I, Words> =
    Preparation<<PrepareReplay as ReplayCase<I, (I, Words)>>::Prepared, crate::fixtures::Oracle>;
/// Restore the same two union schemas for shape and demand checks.
fn union_inputs<I, Words>(
    dictionaries: Words,
    capture: &Capture,
    kit: I,
    operation: OperationId,
) -> Result<UnionSetup<I, Words>, ReplayError>
where
    I: Instruments,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    let data = crate::fixtures::invocation(capture, false, operation)?;
    let dictionary = dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let service = ops::PrepareService::new(
        crate::builder::kernels(dictionaries.clone(), kit.clone()),
        dictionaries,
        kit,
    );
    Ok(Preparation {
        prepared: (service, data.call, data.shapes, dictionary),
        expected: data.oracle,
    })
}

/// Demand all physical columns in the original two union operands.
pub(crate) struct DemandReplay;
impl<Words: ryo_symbols::intern::interface::InternServicePort>
    ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words)> for DemandReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.collect-demands");
    type Prepared = <PrepareReplay as ReplayCase<
        ryo_replay::ComponentKit,
        (ryo_replay::ComponentKit, Words),
    >>::Prepared;
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<(ops::PreparedProgram, ops::PlanNodeId), ops::OperatorFault>;

    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries) = kit;
        union_inputs(

            dictionaries.clone(),
            capture,
            kit.at_point("ryo_operators::prepare::concepts::demands::service::collect_demands"),
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words),
            >>::OPERATION,
        )
    }
    fn run((service, call, shapes, symbols): &mut Self::Prepared) -> Self::Output<'_> {
        use ops::prepare::service as plan;
        let mut logical = plan::logical_program();
        let inputs = [
            ops::PlanInput::Relation(0.into()),
            ops::PlanInput::Relation(1.into()),
        ];
        for (source, shape) in inputs.iter().zip(shapes.iter()) {
            plan::input(&mut logical, *source, shape.clone());
        }
        let node = plan::node(
            &mut logical,
            ops::LogicalNode {
                call,
                inputs: ops::PlanInputList(&inputs),
                scope: ops::StepScope::PerFile,
            },
        );
        plan::emit(&mut logical, 0.into(), node, 0.into());
        service
            .prepare(&logical, &[], symbols)
            .map(|program| (program, node))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ops::prepare::service as plan;
        let Ok((program, node)) = actual else {
            checks.check(
                "prepared-union",
                Err(crate::fixtures::err("union preparation failed")),
            );
            return;
        };
        crate::fixtures::verify_shape(expected, Ok(plan::shape(&program, node).clone()), checks);
        for (name, demands) in [
            ("global-columns", plan::demands(&program)),
            ("rule-columns", plan::rule_demands(&program, 0.into())),
        ] {
            let matching = demands.len() == 2
                && demands.iter().enumerate().all(|(input, demand)| {
                    let ops::Demand::Columns(columns) = &demand.demand else {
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

/// Captured call and production point selected for binding.
pub(crate) trait BindingTarget {
    /// Independently selectable operation.
    const OPERATION: OperationId;
    /// Entry recorded by the owning planner.
    const POINT: &'static str;
    /// Reconstruct the logical call and its historical table answer.
    fn invocation(capture: &Capture) -> Result<crate::fixtures::Invocation, ReplayError>;
}
/// Decode the captured project invocation and its independent row answer.
fn projection(
    capture: &Capture,
    operation: OperationId,
) -> Result<crate::fixtures::Invocation, ReplayError> {
    crate::fixtures::invocation(capture, true, operation)
}
/// Give each preparation entry its own operation, source point and invocation decoder.
macro_rules! target {
    ($case:ident,$op:literal,$point:literal,$restore:path) => {
        #[doc=concat!("Binding target for ",$op,".")]
        pub(crate) struct $case;
        impl BindingTarget for $case {
            const OPERATION: OperationId = OperationId::new($op);
            const POINT: &'static str = $point;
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
pub(crate) struct BindingReplay<T>(std::marker::PhantomData<T>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: BindingTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for BindingReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        ops::OperatorCall,
        Vec<ryo_table::table::schema::Shape>,
        Vec<crate::tables::TestTable>,
        ryo_replay::ComponentKit,
        Words,
        Option<(Tree, Prefix)>,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let data = T::invocation(capture)?;
        let observer = kit.at_point(T::POINT);
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        Ok(Preparation {
            prepared: (
                data.call,
                data.shapes,
                data.tables,
                observer,
                dictionaries,
                Some(file_tree),
            ),
            expected: data.oracle,
        })
    }
    fn run(
        (call, shapes, tables, kit, dictionaries, slot): &mut Self::Prepared,
    ) -> Self::Output<'_> {
        let file_tree = slot.take().ok_or(ops::OperatorFault::NotRun)?;
        let sources = (0..shapes.len()).map(|ordinal| ops::PlanInput::Supplied(ordinal.into()));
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

/// Select one planner operation over the same captured filter, join and antijoin.
pub(crate) trait SelectionPlanTarget {
    /// The operation selected by the runner.
    const OPERATION: OperationId;
    /// The measured production entry.
    const POINT: &'static str;
    /// The source of the captured single-file node table.
    fn nodes() -> ops::PlanInput<'static>;
    /// Closed subgraphs permitted by this source's file scope.
    fn partitions() -> Vec<ops::PartitionSubgraphSnapshot>;
}
/// Bound node stop dependencies.
pub(crate) struct StopMetadata;
impl SelectionPlanTarget for StopMetadata {
    fn partitions() -> Vec<ops::PartitionSubgraphSnapshot> {
        Vec::new()
    }
    fn nodes() -> ops::PlanInput<'static> {
        ops::PlanInput::Supplied(0.into())
    }
    const OPERATION: OperationId = OperationId::new("prepare.stop-metadata");
    const POINT: &'static str =
        "ryo_operators::prepare::concepts::stop_meta::service::populate_stop_metadata";
}
/// Closed subgraphs reached through join operands.
pub(crate) struct Partitions;
impl SelectionPlanTarget for Partitions {
    fn partitions() -> Vec<ops::PartitionSubgraphSnapshot> {
        // The filter projects id as its first column. Its join partner is a supplied table,
        // so only the filter can receive a file-local probe through the original node id.
        vec![ops::PartitionSubgraphSnapshot {
            target_node: 0.into(),
            target_column: 0.into(),
            entry_id: 0.into(),
            keyed_source: 0.into(),
            keyed_col: 0.into(),
            external_nodes: Vec::new(),
            subgraph_nodes: vec![0.into()],
        }]
    }
    fn nodes() -> ops::PlanInput<'static> {
        ops::PlanInput::Catalog {
            input: 0.into(),
            relation: ryo_relations::catalog::types::Relation::SyntaxTree,
            slot: 0.into(),
        }
    }
    const OPERATION: OperationId = OperationId::new("prepare.partitions");
    const POINT: &'static str =
        "ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs";
}
/// Check the prepared graph and its returned rows after measuring the selected planner entry.
pub(crate) struct SelectionPlanReplay<T>(std::marker::PhantomData<T>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    S: ops::SnapshotServicePort + 'static,
    F: FnOnce(ryo_replay::ComponentKit) -> S,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: SelectionPlanTarget,
> ReplayCase<ryo_replay::RecordingKit, ((ryo_replay::RecordingKit, Words, (Tree, Bind)), F)>
    for SelectionPlanReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        super::kernels::SelectGraph,
        ryo_replay::ComponentKit,
        Words,
        Option<(Tree, Prefix)>,
        S,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<
        (
            ops::PreparedSnapshot,
            ops::NodeTable<crate::tables::TestTable>,
        ),
        ops::OperatorFault,
    >;
    fn prepare(
        capture: &Capture,
        kit: ((ryo_replay::RecordingKit, Words, (Tree, Bind)), F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let ((kit, dictionaries, (file, bind)), snapshots) = kit;
        let (graph, expected) = super::kernels::SelectGraph::decode(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                ((ryo_replay::RecordingKit, Words, (Tree, Bind)), F),
            >>::OPERATION,
        )?;
        let observer = kit.at_point(T::POINT);
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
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
        let file_tree = slot.take().ok_or(ops::OperatorFault::NotRun)?;
        let mut work = graph.bind(file_tree, dictionaries.clone(), kit.clone(), T::nodes())?;
        let snapshot = snapshots.snapshot_prepared(&work.plan);
        crate::builder::execute(&mut work).map(|table| (snapshot, table))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ops::StopDepsSnapshot::{None, One};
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
