//! Verify demanded node evaluation helpers and step counts.
use super::service::{cached_recipe, node_lifetime, output_rows, release_temporaries};
use crate::run::interface::Run as _;
use crate::run::service::counts;
use crate::run::types::{NodeTable, RunPhase};
use crate::test_operations::workload;
use crate::{OperatorName, StepScope};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;

#[test]
fn evaluates_demanded_node_and_records_step_counts() {
    let mut work = workload(OperatorName::Project, 3, Off).expect("project workload");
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
    let _recipe = cached_recipe(&mut work.worker, work.node, bound);
    assert_eq!(usize::from(output_rows(&work.worker, &NodeTable::Empty)), 0);
    release_temporaries(&mut work.worker, 0.into());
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
    use crate::operator_catalog::types::OperatorCall;
    use crate::operator_catalog::types::ProjectArguments;
    use crate::prepare::service as preparing;
    use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList};
    use crate::run::service::{protect, rows};
    use crate::run::types::NodeRows;
    use crate::test_tables::{Store, TestTable};
    use crate::test_worker::{self, Context, Inputs};
    use crate::{Prepare as _, Resources as _};
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };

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
        rendered: std::collections::BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off)
            .layer(&ryo_symbols::lookup::types::FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let plan = crate::PrepareService::new(kernels.clone(), ryo_symbols::factory::new(Off), Off)
        .prepare(&logical, &[], context.symbols())
        .expect("chain prepares");
    let driver = crate::RunService::new(
        kernels,
        crate::StopsService::new(
            crate::FunctionItems::all(),
            crate::builder::prefix(Off, &crate::builder::empty_tree()),
            Off,
        ),
        Off,
    );
    let mut buffers = crate::FileBuffers::from(Store::<false>::default());
    let mut inputs = Inputs {
        tables: vec![table.clone()],
        hosted: Vec::new(),
        closed: false,
        file: 0.into(),
        fail_next_fill: false,
        tree: crate::builder::empty_tree(),
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: crate::NativeExtent::Filled,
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
    protect(&mut buffers, &[n0]);
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("protected chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
}

fn prepare_cross_file_chain<K>(
    shape: &ryo_table::table::schema::Shape,
    kernels: K,
    context: &mut crate::test_worker::Context<
        impl ryo_symbols::intern::interface::InternServicePort,
    >,
) -> (crate::PreparedProgram, [crate::PlanNodeId; 3])
where
    K: crate::kernels::concepts::binding::interface::KernelPrepare,
{
    use crate::operator_catalog::types::OperatorCall;
    use crate::operator_catalog::types::ProjectArguments;
    use crate::prepare::service as preparing;
    use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList};
    use crate::{Prepare as _, Resources as _};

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
    let plan = crate::PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off)
        .prepare(&logical, &[], context.symbols())
        .expect("cross-file chain prepares");
    (plan, [n0, n1, n2])
}

#[test]
fn releases_cross_file_single_consumer_constants_unless_protected() {
    use crate::run::service::{protect, request_ended, rows};
    use crate::run::types::NodeRows;
    use crate::test_tables::{Store, TestTable};
    use crate::test_worker::{self, Context, Inputs};
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };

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
        rendered: std::collections::BTreeMap::new(),
        dictionary: ryo_symbols::factory::new(Off)
            .layer(&ryo_symbols::lookup::types::FrozenDictionary::default()),
        bytes: Vec::new(),
    };
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let (plan, [n0, n1, n2]) = prepare_cross_file_chain(&shape, kernels.clone(), &mut context);
    let driver = crate::RunService::new(
        kernels,
        crate::StopsService::new(
            crate::FunctionItems::all(),
            crate::builder::prefix(Off, &crate::builder::empty_tree()),
            Off,
        ),
        Off,
    );
    let mut buffers = crate::FileBuffers::from(Store::<false>::default());
    let mut inputs = Inputs {
        tables: vec![small_table],
        hosted: Vec::new(),
        closed: true,
        file: 0.into(),
        fail_next_fill: false,
        tree: crate::builder::empty_tree(),
        grammar_kinds: TestTable::vocabulary([]),
        grammar_fields: TestTable::vocabulary([]),
        text_policy: Vec::new(),
        extent: crate::NativeExtent::Filled,
    };

    // Tiny tables (<= 128 cells) stay materialized until request_ended so caller reuse memos can inspect them.
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("small cross-file chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
    request_ended(&mut buffers);

    // Larger (> 128 cells) unprotected single-consumer intermediates are released promptly; root n2 stays live!
    inputs.tables = vec![large_table];
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("large cross-file chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
    assert!(matches!(rows(&buffers, n0), NodeRows::Absent));
    request_ended(&mut buffers);

    // Protected (explicitly pinned via protect): n0 stays live while unprotected n1 is released!
    protect(&mut buffers, &[n0]);
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("protected cross-file chain runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Absent));
    request_ended(&mut buffers);

    // In per-file phase, CrossFile constants must NOT be released (shared across files!).
    inputs.closed = false;
    driver
        .run(&plan, n2, &mut buffers, &mut inputs, &mut context)
        .expect("per-file phase runs");
    assert!(matches!(rows(&buffers, n2), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n1), NodeRows::Materialized(_)));
    assert!(matches!(rows(&buffers, n0), NodeRows::Materialized(_)));
}
