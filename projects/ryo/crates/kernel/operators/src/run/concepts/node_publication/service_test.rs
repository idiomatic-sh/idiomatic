//! Verify demanded node evaluation helpers and step counts.
use super::interface::NodePublicationServicePort;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::StepScope;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList};
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::interface::RunServicePort as _;
use crate::run::schema::NodePhase;
use crate::run::schema::PhaseScope;
use crate::run::service_test::ScanRecorder;
use crate::run::service_test::{Calls, Recording};
use crate::run::types::{FileBuffers, KnownStop, NativeExtent, Publication, StopEpoch};
use crate::run::types::{
    FrameSlot, NodeRows, NodeTable, RunPhase, SlotDirty, TableHandle, WorkerStorage,
};
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::steps::types::PlanNodeId;
use crate::stops::interface::StopsServicePort;
use crate::stops::types::StopAnswer;
use crate::test_operations;
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use crate::test_worker::{Context, Inputs};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::{Recorder, Snapshot};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::ops::Index;

mod storage;

#[test]
fn evaluates_demanded_node_and_records_step_counts() {
    let mut work =
        test_operations::workload(OperatorName::Project, 3, Off).expect("project workload");
    let bound = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(
        PhaseScope::from(NodePhase(bound, &RunPhase::File(0.into()))).0,
        bound.lifetime
    );
    assert_eq!(
        PhaseScope::from(NodePhase(
            bound,
            &RunPhase::AfterLastFile(crate::run::types::AdmittedSubjects(&[]))
        ))
        .0,
        StepScope::CrossFile
    );
    work.worker.file()(&mut work.input, &mut work.context)
        .run(&work.plan, work.node)
        .expect("evaluation succeeds");
    let output = work.worker.table(work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
}

#[test]
fn releases_single_consumer_intermediate_tables_while_keeping_shared_and_protected() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "x".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["x".to_owned().into()],
    });
    let table = TestTable::from_rows(&shape, &[&[1], &[2]]);

    // Chain: n0 -> n1 -> n2 (emit n2 only). Both n0 and n1 are Consumers::Single!
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, PlanInput::Relation(0.into()), shape.clone());
    let n0_in = [PlanInput::Relation(0.into())];
    let n0 = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n0_in),
            scope: StepScope::PerFile,
        },
    );
    let n1_in = [PlanInput::Node(n0)];
    let n1 = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n1_in),
            scope: StepScope::PerFile,
        },
    );
    let n2_in = [PlanInput::Node(n1)];
    let n2 = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n2_in),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), n2, 0.into());

    let mut context = Context {
        dictionaries: crate::kernel_fixture::symbols(Off),
        rendered: BTreeMap::new(),
        dictionary: crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let plan = crate::run_factory::planner(
        kernels.clone(),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], context.symbols())
    .expect("chain prepares");
    let tree = crate::run_factory::empty_tree();
    let stops = stop_policy(&tree, kernels.selected_functions().clone());
    let mut buffers = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            stops,
            crate::run_factory::evaluator(Off),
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
    let mut inputs = Inputs {
        tables: vec![table.clone()],
        hosted: Vec::new(),
        closed: false,
        file: 0.into(),
        fail_next_fill: false,
        tree,
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: NativeExtent::Filled,
    };

    buffers.file()(&mut inputs, &mut context)
        .run(&plan, n2)
        .expect("chain runs");
    // Final output n2 is retained; single-consumer intermediates n0 and n1 were released!
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
    assert!(matches!(buffers.rows(n0), NodeRows::Absent));
    buffers.ended();

    // Protecting n0 keeps n0 materialized while still releasing unprotected n1!
    buffers.protect(&[n0]);
    buffers.file()(&mut inputs, &mut context)
        .run(&plan, n2)
        .expect("protected chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
}

fn prepare_cross_file_chain<K>(
    shape: &Shape,
    kernels: K,
    context: &mut Context<impl InternServicePort>,
) -> (PreparedProgram, [PlanNodeId; 3])
where
    K: KernelPrepareServicePort,
{
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["x".to_owned().into()],
    });
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, PlanInput::Relation(0.into()), shape.clone());
    let n0_in = [PlanInput::Relation(0.into())];
    let n0 = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n0_in),
            scope: StepScope::CrossFile,
        },
    );
    let n1_in = [PlanInput::Node(n0)];
    let n1 = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n1_in),
            scope: StepScope::CrossFile,
        },
    );
    let n2_in = [PlanInput::Node(n1)];
    let n2 = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n2_in),
            scope: StepScope::CrossFile,
        },
    );
    builder.emit(&mut logical, 0.into(), n2, 0.into());
    let plan = crate::run_factory::planner(
        kernels,
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], context.symbols())
    .expect("cross-file chain prepares");
    (plan, [n0, n1, n2])
}

#[test]
fn releases_cross_file_single_consumer_constants_unless_protected() {
    let shape = Shape::from(vec![ShapeColumn {
        name: "x".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let small_table = TestTable::from_rows(&shape, &[&[1], &[2]]);
    let large_rows: Vec<[u64; 1]> = (0_u64..200_u64).map(|idx| [idx]).collect();
    let large_refs: Vec<&[u64]> = large_rows.iter().map(AsRef::as_ref).collect();
    let large_table = TestTable::from_rows(&shape, &large_refs);

    let mut context = Context {
        dictionaries: crate::kernel_fixture::symbols(Off),
        rendered: BTreeMap::new(),
        dictionary: crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let (plan, [n0, n1, n2]) = prepare_cross_file_chain(&shape, kernels.clone(), &mut context);
    let tree = crate::run_factory::empty_tree();
    let stops = stop_policy(&tree, kernels.selected_functions().clone());
    let mut buffers = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            stops,
            crate::run_factory::evaluator(Off),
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
    let mut inputs = Inputs {
        tables: vec![small_table],
        hosted: Vec::new(),
        closed: true,
        file: 0.into(),
        fail_next_fill: false,
        tree,
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: NativeExtent::Filled,
    };

    // Tiny tables (<= 128 cells) stay materialized until request_ended so caller reuse memos can inspect them.
    buffers.file()(&mut inputs, &mut context)
        .run(&plan, n2)
        .expect("small cross-file chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
    buffers.request_ended();

    // Larger (> 128 cells) unprotected single-consumer intermediates are released promptly; root n2 stays live!
    inputs.tables = vec![large_table];
    buffers.file()(&mut inputs, &mut context)
        .run(&plan, n2)
        .expect("large cross-file chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
    assert!(matches!(buffers.rows(n0), NodeRows::Absent));
    buffers.request_ended();

    // Protected (explicitly pinned via protect): n0 stays live while unprotected n1 is released!
    buffers.protect(&[n0]);
    buffers.file()(&mut inputs, &mut context)
        .run(&plan, n2)
        .expect("protected cross-file chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
    buffers.request_ended();

    // In per-file phase, CrossFile constants must NOT be released (shared across files!).
    inputs.closed = false;
    buffers.file()(&mut inputs, &mut context)
        .run(&plan, n2)
        .expect("per-file phase runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
}

/// The contents and ownership of each published result.
#[derive(Debug, PartialEq, Eq)]
enum Published {
    Absent,
    Empty,
    Owned(Vec<Vec<u64>>),
    Lent(Vec<Vec<u64>>),
}

impl From<&NodeTable<TableHandle<TestTable>>> for Published {
    fn from(table: &NodeTable<TableHandle<TestTable>>) -> Self {
        match table {
            NodeTable::Absent => Self::Absent,
            NodeTable::Empty => Self::Empty,
            NodeTable::Materialized(TableHandle::Owned(table)) => {
                Self::Owned(table.rows_as_words())
            }
            NodeTable::Materialized(TableHandle::Lent(table)) => Self::Lent(table.rows_as_words()),
        }
    }
}

/// Observable publication state across the two lifetimes and the stop cache.
#[derive(Debug, PartialEq, Eq)]
struct Publications {
    frame: Vec<(PlanNodeId, SlotDirty, Published)>,
    dirty: Vec<FrameSlot>,
    constants: BTreeMap<PlanNodeId, Published>,
    epoch: StopEpoch,
}

impl PartialEq<Publications> for WorkerStorage<TestTable, Shape> {
    fn eq(&self, other: &Publications) -> bool {
        Publications {
            frame: self
                .frame
                .iter()
                .map(|slot| (slot.owner, slot.dirty, Published::from(&slot.value)))
                .collect(),
            dirty: self.frame_dirty.clone(),
            constants: self
                .constants
                .iter()
                .map(|(&id, table)| (id, Published::from(table)))
                .collect(),
            epoch: self.known_epoch,
        } == *other
    }
}

const OUTPUT_ROWS: &str = "ryo_operators::run::concepts::worker_recipe::service::output_rows";

#[test]
fn only_overwriting_a_live_slot_invalidates_cached_stop_answers() {
    let observed = Recorder::default();
    let published = Recorder::default();
    check_installations(&super::factory::new(
        published.clone(),
        crate::run::concepts::worker_recipe::factory::new(
            ScanRecorder {
                scope: "recipe-only",
                events: observed.clone(),
            },
            crate::run::concepts::writers::factory::new(Off),
        ),
    ));
    assert_eq!(published, Calls(INSTALL, 8));
    // Publishing and rolling over these slots must not reinspect the recipe output.
    assert_eq!(observed, Calls(OUTPUT_ROWS, 1));
}

#[test]
fn publishing_keeps_the_recipe_and_publication_recorders_separate() {
    // Both recorders have the same type. Give the recipe recorder a distinct history.
    let recipe = Recorder::default();
    let published = Recorder::default();
    check_rollover(&super::factory::new(
        recipe.clone(),
        crate::run::concepts::worker_recipe::factory::new(
            Off,
            crate::run::concepts::writers::factory::new(Off),
        ),
    ));
    check(&super::factory::new(
        published.clone(),
        crate::run::concepts::worker_recipe::factory::new(
            recipe.clone(),
            crate::run::concepts::writers::factory::new(Off),
        ),
    ));
    assert_eq!(recipe, Calls(INSTALL, 4));
    assert_eq!(published, Calls(INSTALL, 1));
}

const INSTALL: &str = "ryo_operators::run::service::install";

fn check<R>(
    service: &(impl NodePublicationServicePort<Recipes = R> + ObservationServicePort<Kit = Recorder>),
) where
    R: WorkerRecipeServicePort<Kit = Recorder>,
{
    assert_eq!(
        service.operation_observer(),
        &Recording(Snapshot::default())
    );
    assert_eq!(service.recipes().observer(), &Calls(INSTALL, 4));
    check_first_write(service);
    assert_eq!(service.operation_observer(), &Calls(INSTALL, 1));
    assert_eq!(service.recipes().observer(), &Calls(INSTALL, 4));
}

fn check_first_write<E>(service: &E)
where
    E: NodePublicationServicePort,
{
    let mut frame = FileBuffers::from(Store::<false>::default());
    let node = PlanNodeId::from(1);
    assert!(frame.scratch.constants.is_empty());
    E::Session::from((service, FrameLoan(&mut frame))).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::CrossFile,
    );
    assert!(matches!(
        frame.scratch.constants.get(&node),
        Some(NodeTable::Empty)
    ));
}

fn check_installations<E>(evaluator: &E)
where
    E: NodePublicationServicePort<Recipes: WorkerRecipeServicePort<Kit = ScanRecorder>>
        + ObservationServicePort<Kit = Recorder>,
{
    assert_eq!(
        evaluator.operation_observer(),
        &Recording(Snapshot::default())
    );
    assert_eq!(evaluator.recipes().observer().scope, "recipe-only");
    assert_eq!(evaluator.recipes().observer().events, Calls(OUTPUT_ROWS, 0));
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = crate::test_dispatch::numeric_shape(1);
    let local = TestTable::from_rows(&shape, &[&[5], &[3]]);
    let shared = TestTable::from_rows(&shape, &[&[17]]);
    let node = PlanNodeId::from(0);
    let per_file = Publication(NodeTable::Materialized(TableHandle::Owned(local)));
    let cross_file = Publication(NodeTable::Materialized(TableHandle::Lent(shared)));
    check_recipe_rows(evaluator.recipes(), &mut buffers, &per_file);
    assert_eq!(evaluator.recipes().observer().events, Calls(OUTPUT_ROWS, 1));
    let first = Publications {
        frame: vec![(
            node,
            SlotDirty::Queued,
            Published::Owned(vec![vec![5], vec![3]]),
        )],
        dirty: vec![FrameSlot(0)],
        constants: BTreeMap::new(),
        epoch: StopEpoch(1),
    };
    assert_eq!(buffers.scratch.known_epoch, StopEpoch(1));
    assert_ne!(buffers.scratch, first);
    E::Session::from((evaluator, FrameLoan(&mut buffers))).install(
        node,
        per_file,
        StepScope::PerFile,
    );
    assert_eq!(buffers.scratch, first);
    let both = Publications {
        constants: BTreeMap::from([(node, Published::Lent(vec![vec![17]]))]),
        ..first
    };
    assert_ne!(buffers.scratch, both);
    E::Session::from((evaluator, FrameLoan(&mut buffers))).install(
        node,
        cross_file,
        StepScope::CrossFile,
    );
    assert_eq!(buffers.scratch, both);
    let replaced = Publications {
        frame: vec![(node, SlotDirty::Queued, Published::Empty)],
        epoch: StopEpoch(2),
        ..both
    };
    assert_eq!(buffers.store.pooled_tables(), 0);
    assert_ne!(buffers.scratch, replaced);
    E::Session::from((evaluator, FrameLoan(&mut buffers))).install(
        node,
        Publication(NodeTable::Empty),
        StepScope::PerFile,
    );
    assert_eq!(buffers.scratch, replaced);
    assert_eq!(buffers.store.pooled_tables(), 1);
    let removed = Publications {
        constants: BTreeMap::new(),
        epoch: StopEpoch(3),
        ..replaced
    };
    assert_ne!(buffers.scratch, removed);
    E::Session::from((evaluator, FrameLoan(&mut buffers))).install(
        node,
        Publication(NodeTable::Absent),
        StepScope::CrossFile,
    );
    assert_eq!(buffers.scratch, removed);
    assert_eq!(buffers.store.pooled_tables(), 1);

    assert_eq!(evaluator.operation_observer(), &Calls(INSTALL, 4));
    check_rollover(evaluator);
    assert_eq!(evaluator.operation_observer(), &Calls(INSTALL, 8));
}

fn check_recipe_rows<W>(
    recipes: &W,
    buffers: &mut FileBuffers<Store>,
    publication: &Publication<TestTable>,
) where
    W: WorkerRecipeServicePort,
{
    assert_eq!(
        W::Session::from((recipes, FrameLoan(&mut *buffers))).output_rows(publication),
        2_usize.into()
    );
}

fn check_rollover<E>(evaluator: &E)
where
    E: NodePublicationServicePort,
{
    for scope in [StepScope::PerFile, StepScope::CrossFile] {
        let mut frame = FileBuffers::from(Store::<false>::default());
        let last = StopEpoch(u32::MAX);
        frame.scratch.known_epoch = last;
        frame.scratch.known.push(KnownStop {
            epoch: last,
            seen_empty_mask: frame.scratch.empty_fills_mask,
            seen_overflow: frame.scratch.empty_fills_overflow,
            answer: StopAnswer::Empty,
        });
        let node = 0.into();
        E::Session::from((evaluator, FrameLoan(&mut frame))).install(
            node,
            Publication(NodeTable::Empty),
            scope,
        );
        assert_eq!(frame.scratch.known_epoch, last);
        assert_eq!(frame.scratch.known[0].epoch, last);
        E::Session::from((evaluator, FrameLoan(&mut frame))).install(
            node,
            Publication(NodeTable::Empty),
            scope,
        );
        assert_eq!(frame.scratch.known_epoch, StopEpoch(1));
        assert_eq!(frame.scratch.known[0].epoch, StopEpoch(0));
    }
}

fn stop_policy<Tree, F>(
    tree: &Tree,
    functions: F,
) -> impl StopsServicePort<Store, Selection = F> + Clone + use<Tree, F>
where
    F: ScalarSelectionServicePort + Clone + Send + Sync,
    Tree: TreeReadServicePort,
{
    crate::stops::factory::new(
        crate::stops::concepts::decision::factory::new(
            crate::run_factory::evaluation(functions, &Off),
            crate::stops::concepts::sets::factory::new(Off),
            Off,
        ),
        crate::run_factory::prefix(Off, tree),
        &Off,
    )
}
