//! Verify demanded node evaluation helpers and step counts.
use super::service;
use super::service::{node_lifetime, output_rows};
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::prepare::service as preparing;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList};
use crate::run::interface::RunServicePort as _;
use crate::run::service as run;
use crate::run::service::{counts, rows};
use crate::run::types::{NodeRows, NodeTable, RunPhase};
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{Context, Inputs};
use crate::{
    FileBuffers, FunctionItems, NativeExtent, OperatorName, PlanNodeId, Prepare as _,
    PrepareService, PreparedProgram, Resources as _, StepScope, StopsService, test_operations,
    test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::collections::BTreeMap;

#[test]
fn evaluates_demanded_node_and_records_step_counts() {
    let mut work =
        test_operations::workload(OperatorName::Project, 3, Off).expect("project workload");
    let bound = crate::prepare::service::bound_node(&work.plan, work.node);
    assert_eq!(
        node_lifetime(bound, &RunPhase::File(0.into())),
        bound.lifetime
    );
    assert_eq!(
        node_lifetime(
            bound,
            &RunPhase::AfterLastFile(crate::AdmittedSubjects(&[]))
        ),
        StepScope::CrossFile
    );
    let _recipe = service::cached_recipe(&mut work.worker, work.node, bound);
    assert_eq!(usize::from(output_rows(&work.worker, &NodeTable::Empty)), 0);
    service::release_temporaries(&mut work.worker, 0.into());
    work.driver
        .run(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("evaluation succeeds");
    let output = crate::run::service::table(&work.worker, work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
    assert_eq!(u64::from(counts(&work.worker).step_runs), 1);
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
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, PlanInput::Relation(0.into()), shape.clone());
    let n0_in = [PlanInput::Relation(0.into())];
    let n0 = preparing::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n0_in),
            scope: StepScope::PerFile,
        },
    );
    let n1_in = [PlanInput::Node(n0)];
    let n1 = preparing::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n1_in),
            scope: StepScope::PerFile,
        },
    );
    let n2_in = [PlanInput::Node(n1)];
    let n2 = preparing::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n2_in),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), n2, 0.into());

    let mut context = Context {
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let plan = PrepareService::new(
        kernels.clone(),
        ryo_symbols::factory::new(Off),
        ryo_relations::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], context.symbols())
    .expect("chain prepares");
    let tree = crate::builder::empty_tree();
    let driver = crate::run::factory::new::<
        crate::test_tables::Store,
        crate::test_tables::Store<true>,
        _,
        _,
        _,
    >(
        kernels,
        StopsService::new(
            FunctionItems::all(),
            crate::builder::prefix(Off, &tree),
            Off,
        ),
        Off,
    );
    let mut buffers = FileBuffers::from(Store::<false>::default());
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

    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("chain runs");
    // Final output n2 is retained; single-consumer intermediates n0 and n1 were released!
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
    assert!(matches!(rows(&buffers, n0), NodeRows::Absent));
    crate::run::service::ended(&mut buffers);

    // Protecting n0 keeps n0 materialized while still releasing unprotected n1!
    run::protect(&mut buffers, &[n0]);
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("protected chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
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
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, PlanInput::Relation(0.into()), shape.clone());
    let n0_in = [PlanInput::Relation(0.into())];
    let n0 = preparing::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n0_in),
            scope: StepScope::CrossFile,
        },
    );
    let n1_in = [PlanInput::Node(n0)];
    let n1 = preparing::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n1_in),
            scope: StepScope::CrossFile,
        },
    );
    let n2_in = [PlanInput::Node(n1)];
    let n2 = preparing::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&n2_in),
            scope: StepScope::CrossFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), n2, 0.into());
    let plan = PrepareService::new(
        kernels,
        ryo_symbols::factory::new(Off),
        ryo_relations::factory::new(Off),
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
    let driver = crate::run::factory::new::<
        crate::test_tables::Store,
        crate::test_tables::Store<true>,
        _,
        _,
        _,
    >(
        kernels,
        StopsService::new(
            FunctionItems::all(),
            crate::builder::prefix(Off, &tree),
            Off,
        ),
        Off,
    );
    let mut buffers = FileBuffers::from(Store::<false>::default());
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
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("small cross-file chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
    run::request_ended(&mut buffers);

    // Larger (> 128 cells) unprotected single-consumer intermediates are released promptly; root n2 stays live!
    inputs.tables = vec![large_table];
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("large cross-file chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
    assert!(matches!(rows(&buffers, n0), NodeRows::Absent));
    run::request_ended(&mut buffers);

    // Protected (explicitly pinned via protect): n0 stays live while unprotected n1 is released!
    run::protect(&mut buffers, &[n0]);
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("protected cross-file chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
    run::request_ended(&mut buffers);

    // In per-file phase, CrossFile constants must NOT be released (shared across files!).
    inputs.closed = false;
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("per-file phase runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
}
