//! Verify logical graph binding resolves shapes, demands, and recipes.
use super::interface::BindingServicePort as _;
use crate::compare::service::CompareService;
use crate::kernels::service::KernelsService;
use crate::prepare::interface::Prepare as _;
use crate::prepare::service as prepare;
use crate::prepare::service::{PrepareService, shape};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::{FunctionItems, OperatorCall, OperatorCatalogService, OperatorItems, ProjectArguments};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

#[test]
fn binds_logical_projection_graph() {
    let mut logical = prepare::logical_program();
    let src_shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    prepare::input(&mut logical, PlanInput::Relation(0.into()), src_shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let inputs = [PlanInput::Relation(0.into())];
    let n = prepare::node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    prepare::emit(&mut logical, 0.into(), n, 0.into());
    let kernels = KernelsService::new(
        &OperatorCatalogService::new(OperatorItems::all(), Off),
        CompareService::new(FunctionItems::all(), Off),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let prepare = PrepareService::new(
        kernels,
        ryo_symbols::factory::new(Off),
        ryo_relations::factory::new(Off),
        Off,
    );
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let skeleton = prepare
        .build_graph(&logical, &mut symbols)
        .expect("graph builds");
    assert_eq!(skeleton.as_ref().nodes.len(), 1);
    let prepared = prepare
        .prepare(&logical, &[], &mut symbols)
        .expect("logical graph binds");
    assert_eq!(shape(&prepared, n).as_ref().len(), 1);
}

#[test]
fn build_graph_refuses_forward_references_and_undeclared_outputs_before_binding() {
    let kit = Recorder::default();
    let service = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        ryo_relations::factory::new(kit.clone()),
        kit.clone(),
    );
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let inputs = [PlanInput::Node(1.into())];
    let mut forward = prepare::logical_program();
    let _node = prepare::node(
        &mut forward,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let mut missing_output = prepare::logical_program();
    prepare::emit(&mut missing_output, 0.into(), 0.into(), 0.into());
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

#[test]
fn graph_keeps_resolved_inputs_only_when_the_projection_itself_failed() {
    let words = ryo_symbols::factory::new(Off);
    let mut symbols = words.layer(&FrozenDictionary::default());
    let service = PrepareService::new(
        crate::test_worker::kernels(words.clone(), Off),
        words,
        ryo_relations::factory::new(Off),
        Off,
    );
    let requested = ColumnName::from("absent".to_owned());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![requested.clone()],
    });
    let supplied = [PlanInput::Relation(0.into())];
    let absent = [PlanInput::Relation(1.into())];
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let mut logical = prepare::logical_program();
    prepare::input(&mut logical, supplied[0], shape.clone());
    for inputs in [&supplied, &absent] {
        let _node = prepare::node(
            &mut logical,
            LogicalNode {
                call: &project,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
    }
    let bound = service
        .build_graph(&logical, &mut symbols)
        .expect("valid graph ordinals");
    let [rejected, missing] = bound.as_ref().nodes.as_slice() else {
        panic!("both faulty nodes must keep their ordinal");
    };
    assert_eq!(rejected.source_shapes, std::slice::from_ref(&shape));
    assert_eq!(
        rejected.fault,
        Some(crate::OperatorFault::NoColumnNamed(Box::new(
            crate::NoColumnNamedFault {
                name: requested,
                shape
            }
        )))
    );
    assert_eq!(missing.source_shapes, []);
    assert_eq!(missing.fault, Some(crate::OperatorFault::MissingInput));
}
