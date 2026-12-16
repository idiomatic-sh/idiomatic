//! Verify demanded node evaluation helpers and step counts.
use super::interface::EvaluateServicePort;
use super::service::node_lifetime;
use crate::compare::types::FunctionItems;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::StepScope;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList};
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::run::types::{FileBuffers, KnownStop, NativeExtent, Publication, StopEpoch};
use crate::run::types::{NodeRows, NodeTable, RunPhase};
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use crate::test_operations;
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use crate::test_worker::{Context, Inputs};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::collections::BTreeMap;
use std::ops::Index;

#[test]
fn evaluates_demanded_node_and_records_step_counts() {
    let mut work =
        test_operations::workload(OperatorName::Project, 3, Off).expect("project workload");
    let bound = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(
        node_lifetime(bound, &RunPhase::File(0.into())),
        bound.lifetime
    );
    assert_eq!(
        node_lifetime(
            bound,
            &RunPhase::AfterLastFile(crate::run::types::AdmittedSubjects(&[]))
        ),
        StepScope::CrossFile
    );
    let frame = work.worker.frame_mut();
    let _recipe = frame
        .store
        .cached_recipe(&mut frame.scratch, work.node, bound);
    assert_eq!(usize::from(frame.store.output_rows(&NodeTable::Empty)), 0);
    frame
        .store
        .release_temporaries(&mut frame.scratch, 0.into());
    file_run::new(&mut work.worker, &mut work.input, &mut work.context)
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
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let plan = crate::builder::planner(
        kernels.clone(),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(ryo_symbols::factory::new(Off), Off),
        Off,
    )
    .prepare(&logical, &[], context.symbols())
    .expect("chain prepares");
    let tree = crate::builder::empty_tree();
    let mut buffers = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::builder::evaluation(FunctionItems, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                crate::builder::prefix(Off, &tree),
            ),
            crate::run::concepts::evaluate::factory::new(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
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

    file_run::new(&mut buffers, &mut inputs, &mut context)
        .run(&plan, n2)
        .expect("chain runs");
    // Final output n2 is retained; single-consumer intermediates n0 and n1 were released!
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
    assert!(matches!(buffers.rows(n0), NodeRows::Absent));
    buffers.ended();

    // Protecting n0 keeps n0 materialized while still releasing unprotected n1!
    buffers.protect(&[n0]);
    file_run::new(&mut buffers, &mut inputs, &mut context)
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
    let plan = crate::builder::planner(
        kernels,
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(ryo_symbols::factory::new(Off), Off),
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
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let (plan, [n0, n1, n2]) = prepare_cross_file_chain(&shape, kernels.clone(), &mut context);
    let tree = crate::builder::empty_tree();
    let mut buffers = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::builder::evaluation(FunctionItems, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                crate::builder::prefix(Off, &tree),
            ),
            crate::run::concepts::evaluate::factory::new(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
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
    file_run::new(&mut buffers, &mut inputs, &mut context)
        .run(&plan, n2)
        .expect("small cross-file chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
    buffers.request_ended();

    // Larger (> 128 cells) unprotected single-consumer intermediates are released promptly; root n2 stays live!
    inputs.tables = vec![large_table];
    file_run::new(&mut buffers, &mut inputs, &mut context)
        .run(&plan, n2)
        .expect("large cross-file chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
    assert!(matches!(buffers.rows(n0), NodeRows::Absent));
    buffers.request_ended();

    // Protected (explicitly pinned via protect): n0 stays live while unprotected n1 is released!
    buffers.protect(&[n0]);
    file_run::new(&mut buffers, &mut inputs, &mut context)
        .run(&plan, n2)
        .expect("protected cross-file chain runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Absent));
    buffers.request_ended();

    // In per-file phase, CrossFile constants must NOT be released (shared across files!).
    inputs.closed = false;
    file_run::new(&mut buffers, &mut inputs, &mut context)
        .run(&plan, n2)
        .expect("per-file phase runs");
    assert!(matches!(buffers.rows(n2), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n1), NodeRows::Materialized(_)));
    assert!(matches!(buffers.rows(n0), NodeRows::Materialized(_)));
}

#[test]
fn only_overwriting_a_live_slot_invalidates_cached_stop_answers() {
    check(&super::factory::new(Off));
}

fn check(evaluator: &impl EvaluateServicePort) {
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
        evaluator.install(&mut frame, node, Publication(NodeTable::Empty), scope);
        assert_eq!(frame.scratch.known_epoch, last);
        assert_eq!(frame.scratch.known[0].epoch, last);
        evaluator.install(&mut frame, node, Publication(NodeTable::Empty), scope);
        assert_eq!(frame.scratch.known_epoch, StopEpoch(1));
        assert_eq!(frame.scratch.known[0].epoch, StopEpoch(0));
    }
}
