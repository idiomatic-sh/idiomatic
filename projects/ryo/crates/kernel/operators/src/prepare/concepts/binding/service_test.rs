//! Verify logical graph binding resolves shapes, demands, and recipes.
use super::interface::GraphBinding as _;
use crate::compare::service::CompareService;
use crate::kernels::service::KernelsService;
use crate::prepare::interface::Prepare as _;
use crate::prepare::service::{PrepareService, emit, input, logical_program, node, shape};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::{OperatorCall, ProjectArguments};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::{CellKind, Shape, ShapeColumn};

#[test]
fn binds_logical_projection_graph() {
    let mut logical = logical_program();
    let src_shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    input(&mut logical, PlanInput::Relation(0.into()), src_shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let inputs = [PlanInput::Relation(0.into())];
    let n = node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    emit(&mut logical, 0.into(), n, 0.into());
    let kernels = KernelsService::new(
        &crate::OperatorCatalogService::new(crate::OperatorItems::all(), Off),
        CompareService::new(crate::FunctionItems::all(), Off),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(Off), Off);
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let skeleton = prepare
        .build_graph(&logical, &mut symbols)
        .expect("graph builds");
    assert_eq!(skeleton.as_ref().nodes.len(), 1);
    let prepared = prepare
        .prepare(&logical, &[], &mut symbols)
        .expect("logical graph binds");
    assert_eq!(
        ryo_table::table::service::columns(shape(&prepared, n)).len(),
        1
    );
}

#[test]
fn build_graph_refuses_forward_references_and_undeclared_outputs_before_binding() {
    let kit = instrumentation::recording::Recorder::default();
    let service = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let inputs = [PlanInput::Node(1.into())];
    let mut forward = logical_program();
    let _node = node(
        &mut forward,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let mut missing_output = logical_program();
    emit(&mut missing_output, 0.into(), 0.into(), 0.into());
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    for program in [&forward, &missing_output] {
        assert!(matches!(
            service.prepare(program, &[], &mut symbols),
            Err(crate::OperatorFault::WrongOperation)
        ));
    }
    let snapshot = kit.snapshot().expect("graph faults close both services");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 2);
    assert_eq!(points["operators.prepare"].calls, 2);
    let graph = &points["ryo_operators::prepare::concepts::binding::service::build_graph"];
    assert_eq!(graph.calls, 2);
    assert_eq!(graph.outcomes["Failed"], 2);
}
