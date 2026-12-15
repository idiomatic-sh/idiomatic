//! Prepare shared typed nodes over immutable source shapes.
use divan::Bencher;
use instrumentation::Off;
use ryo_operators::{self as ops, KernelPrepare as _, Prepare as _, PreparedSnapshots as _};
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
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: BindingTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, Tree)>
    for BindingReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        ops::OperatorCall,
        Vec<ryo_table::table::schema::Shape>,
        Vec<crate::tables::TestTable>,
        ryo_replay::ComponentKit,
        Words,
        Option<Tree>,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, Tree),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let data = T::invocation(capture)?;
        let observer = kit.at_point(T::POINT);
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
        let mut work = crate::builder::restore(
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
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: SelectionPlanTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, Tree)>
    for SelectionPlanReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        super::kernels::SelectGraph,
        ryo_replay::ComponentKit,
        Words,
        Option<Tree>,
        PreparedSnapshotGraph<ryo_replay::ComponentKit>,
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
        kit: (ryo_replay::RecordingKit, Words, Tree),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let (graph, expected) = super::kernels::SelectGraph::decode(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, Tree),
            >>::OPERATION,
        )?;
        let observer = kit.at_point(T::POINT);
        Ok(Preparation {
            prepared: (
                graph,
                observer.clone(),
                dictionaries,
                Some(file_tree),
                prepared_snapshots(observer),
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

use super::operator_catalog::{PrefixInput, SyntaxQuery, prefix_shape, prefix_steps};
/// Compile a captured prefix before activating any file-local matchers.
fn compile_prefix<Tree, Words>(
    file_tree: Tree,
    dictionaries: Words,
    input: &PrefixInput,
    kit: ryo_replay::ComponentKit,
) -> Result<crate::builder::Work<ryo_replay::ComponentKit, Tree, Words>, ops::OperatorFault>
where
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    use crate::{
        builder,
        tables::{Store, TestTable},
    };
    use ops::prepare::service as plan;
    let (mut dictionary, grammar_kinds, grammar_fields) = input.grammar();
    let columns = [0.into(), 1.into(), 2.into(), 3.into(), 4.into()];
    let source = ops::PlanInput::Tree(ops::TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
        form: ops::TreeForm::Elements,
        columns: &columns,
    });
    let edges = ops::PlanInput::Tree(ops::TreeInput {
        relation: 1.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxChild,
        slot: 1.into(),
        form: ops::TreeForm::Edges,
        columns: &columns,
    });
    let shape = prefix_shape(ops::TreeForm::Elements);
    let steps = prefix_steps(&input.query, source, edges);
    let mut logical = plan::logical_program();
    plan::input(&mut logical, source, shape.clone());
    if matches!(
        input.query,
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. }
    ) {
        plan::input(&mut logical, edges, prefix_shape(ops::TreeForm::Edges));
    }
    let node = steps
        .iter()
        .map(|(call, inputs)| {
            plan::node(
                &mut logical,
                ops::LogicalNode {
                    call,
                    inputs: ops::PlanInputList(inputs),
                    scope: ops::StepScope::PerFile,
                },
            )
        })
        .last()
        .ok_or(ops::OperatorFault::MissingInput)?;
    plan::emit(&mut logical, 0.into(), node, 0.into());
    let kernels = builder::kernels(dictionaries.clone(), kit.clone());
    let plan = ops::PrepareService::new(kernels.clone(), dictionaries.clone(), kit.clone())
        .prepare(&logical, grammar_kinds.vocabulary_words(), &mut dictionary)?;
    let mut tree = file_tree;
    input.populate(&mut tree);
    let worker = ops::FileBuffers::from(Store::<false>::default());
    let text_policy = input.text_policy();
    Ok(builder::Work {
        driver: ops::RunService::new(
            kernels,
            ops::StopsService::new(ryo_operators::FunctionItems::all(), kit.clone()),
            kit,
        ),
        plan,
        worker,
        input: builder::Inputs {
            tables: vec![TestTable::from_rows(&shape, &[])],
            hosted: Vec::new(),
            closed: false,
            file: 7.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds,
            grammar_fields,
            text_policy,
            extent: ops::NativeExtent::Own,
        },
        context: builder::Context {
            dictionaries,
            dictionary,
            bytes: input.source.as_bytes().to_vec(),
            rendered: std::collections::BTreeMap::new(),
        },
        node,
    })
}

/// Activate a fresh worker against either the original plan or its validated snapshot.
fn activate_prefix(
    work: &mut crate::builder::Work<
        ryo_replay::ComponentKit,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
    >,
    scan: &ops::prefix::PrefixService<
        ryo_replay::ComponentKit,
        impl ryo_tree::tree_lookup::interface::TreeLookupServicePort,
    >,
) {
    ops::prefix::begin_active_selection(&mut work.worker);
    ops::prefix::activate_root(&mut work.worker, &work.plan, work.node);
    scan.execute_active_pass(
        &work.plan,
        &ops::PrefixPassInput {
            tree: work.input.tree.as_ref(),
            source: work.context.bytes.as_slice().into(),
            kind_words: work.input.grammar_kinds.vocabulary_words(),
            field_words: work.input.grammar_fields.vocabulary_words(),
            text_kinds: &work.input.text_policy,
        },
        |_| ops::NativeExtent::Own,
        &mut work.worker,
    );
}

/// Bind and activate the original file's syntax prefix.
fn prefix_work<Tree, Words>(
    file_tree: Tree,
    dictionaries: Words,
    input: &PrefixInput,
    kit: ryo_replay::ComponentKit,
) -> Result<crate::builder::Work<ryo_replay::ComponentKit, Tree, Words>, ops::OperatorFault>
where
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    let mut work = compile_prefix(file_tree, dictionaries, input, kit.clone())?;
    let scan = ops::prefix::PrefixService::new(kit, work.input.tree.lookup().clone());
    activate_prefix(&mut work, &scan);
    Ok(work)
}

/// Decode one captured file and its independently recorded node IDs.
fn prefix_fixture(
    capture: &Capture,
    operation: OperationId,
) -> Result<(PrefixInput, crate::fixtures::Oracle), ReplayError> {
    use crate::fixtures::err;
    if capture.operation_count(operation)? != 1 {
        return Err(err("expected a single prefix program"));
    }
    let input: PrefixInput = serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
    let dimensions = match input.query {
        SyntaxQuery::Single { .. } => (4, 3),
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. } => {
            (7, 2)
        }
    };
    if (input.kinds.len(), input.tokens.len()) != dimensions {
        return Err(err("captured grammar or token count differs"));
    }
    let expected = crate::fixtures::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?,
    )?;
    Ok((input, expected))
}

/// Price compilation while verifying all resulting prefix hits.
pub(crate) struct PrefixReplay<T>(std::marker::PhantomData<T>);
impl<
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: PrefixTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, Tree)>
    for PrefixReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (PrefixInput, ryo_replay::ComponentKit, Words, Option<Tree>);
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, Tree),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, Tree),
            >>::OPERATION,
        )?;
        Ok(Preparation {
            prepared: (input, kit.at_point(T::POINT), dictionaries, Some(file_tree)),
            expected,
        })
    }
    fn run((input, kit, dictionaries, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let file_tree = slot.take().ok_or(ops::OperatorFault::NotRun)?;
        crate::builder::execute(&mut prefix_work(
            file_tree,
            dictionaries.clone(),
            input,
            kit.clone(),
        )?)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Select the planner or worker entry that owns a syntax operation.
pub(crate) trait PrefixTarget {
    /// Manifest operation.
    const OPERATION: OperationId;
    /// Single priced service entry.
    const POINT: &'static str;
}

/// Time hit materialization after compiling and activating the prefix.
pub(crate) struct HitReplay<T>(std::marker::PhantomData<T>);
impl<
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: PrefixTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, Tree)> for HitReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = crate::builder::Work<ryo_replay::ComponentKit, Tree, Words>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, Tree),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, Tree),
            >>::OPERATION,
        )?;
        let prepared = prefix_work(
            file_tree,
            dictionaries.clone(),
            &input,
            kit.at_point(T::POINT),
        )
        .map_err(crate::fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        crate::builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Extract a compiled graph, reconstruct it and check the restored graph's actual rows.
pub(crate) struct SnapshotReplay<T>(std::marker::PhantomData<T>);
impl<
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: PrefixTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, Tree)>
    for SnapshotReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        crate::builder::Work<ryo_replay::ComponentKit, Tree, Words>,
        PreparedSnapshotGraph<ryo_replay::ComponentKit>,
        ops::prefix::PrefixService<ryo_replay::ComponentKit, Tree::Lookup>,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<
        Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>,
        ops::PreparedRestoreFault,
    >;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, Tree),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, Tree),
            >>::OPERATION,
        )?;
        let observer = kit.at_point(T::POINT);
        let reader = file_tree.lookup().clone();
        let work = compile_prefix(file_tree, dictionaries.clone(), &input, observer.clone())
            .map_err(crate::fixtures::err)?;
        Ok(Preparation {
            prepared: (
                work,
                prepared_snapshots(observer.clone()),
                ops::prefix::PrefixService::new(observer, reader),
            ),
            expected,
        })
    }
    fn run((work, snapshots, scan): &mut Self::Prepared) -> Self::Output<'_> {
        let snapshot = snapshots.snapshot_prepared(&work.plan);
        work.plan = snapshots.restore_prepared(snapshot)?;
        activate_prefix(work, scan);
        Ok(crate::builder::execute(work))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => crate::fixtures::verify(expected, rows, checks),
            Err(fault) => checks.check("restore", Err(crate::fixtures::err(format!("{fault:?}")))),
        }
    }
}

/// Bind node and prefix conversion to the same format and recorder.
#[must_use = "keep the configured graph"]
fn prepared_snapshots<I>(kit: I) -> PreparedSnapshotGraph<I>
where
    I: Instruments,
{
    let steps = ryo_operators::StepSnapshotService::new(kit.clone());
    let patterns = ryo_operators::PatternSnapshotService::new(kit.clone());
    let prefixes = ryo_operators::PrefixSnapshotService::new(steps.clone(), patterns, kit.clone());
    ryo_operators::PreparedSnapshotService::new(steps, prefixes, kit)
}

/// Concrete graph retained by roots that use the standard format.
type PreparedSnapshotGraph<I> = ryo_operators::PreparedSnapshotService<
    ryo_operators::StepSnapshotService<I>,
    ryo_operators::PrefixSnapshotService<
        ryo_operators::StepSnapshotService<I>,
        ryo_operators::PatternSnapshotService<I>,
        I,
    >,
    I,
>;
