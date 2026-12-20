//! Verify logical graph binding resolves shapes, demands, and recipes.
use super::interface::GraphBindingServicePort;
use crate::kernel_prepare::interface::OperatorShapeServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::demands::interface::DemandsServicePort as _;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::{AdmissionFaults, LogicalProgram};
use crate::prepare::types::{ColumnOrigin, EmissionMode, Gate, InputSet, RowFailure, StepSummary};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::prepare::types::{PreparedNode, PreparedProgram};
use crate::run::service_test::{Calls, ScanRecorder};
use crate::{operator_catalog::types::OperatorCall, operator_catalog::types::ProjectArguments};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

#[test]
fn binds_logical_projection_graph() {
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let src_shape = Shape::from(vec![ShapeColumn {
        name: String::from("id").into(),
        kind: CellKind::Node,
    }]);
    builder.input(&mut logical, PlanInput::Relation(0.into()), src_shape);
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let inputs = [PlanInput::Relation(0.into())];
    let n = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), n, 0.into());
    let kernels = crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let prepare = crate::run_factory::planner(
        kernels.clone(),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    );
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let demands =
        crate::prepare::concepts::demands::factory::new(crate::kernel_fixture::symbols(Off), Off);
    let binding = super::factory::new(
        kernels,
        demands,
        crate::run_factory::relation_catalog(Off),
        Off,
    );
    let skeleton = binding
        .build_graph(&logical, &mut symbols)
        .expect("graph builds");
    assert_eq!(skeleton.as_ref().nodes.len(), 1);
    let prepared = prepare
        .prepare(&logical, &[], &mut symbols)
        .expect("logical graph binds");
    assert_eq!(PreparedNode::from((&prepared, n)).shape.as_ref().len(), 1);
}

#[test]
fn build_graph_refuses_forward_references_and_undeclared_outputs_before_binding() {
    let kit = Recorder::default();
    let service = crate::run_factory::planner(
        crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), kit.clone()),
        crate::kernel_fixture::symbols(kit.clone()),
        crate::run_factory::relation_catalog(kit.clone()),
        crate::run_factory::prefix_compiler(
            crate::kernel_fixture::symbols(kit.clone()),
            kit.clone(),
        ),
        kit.clone(),
    );
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("id").into()],
    });
    let inputs = [PlanInput::Node(1.into())];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut forward = LogicalProgram::default();
    let _node = builder.node(
        &mut forward,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    let mut missing_output = LogicalProgram::default();
    builder.emit(&mut missing_output, 0.into(), 0.into(), 0.into());
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    for program in [&forward, &missing_output] {
        assert!(matches!(
            service.prepare(program, &[], &mut symbols),
            Err(OperatorFault::WrongOperation)
        ));
    }
    let snapshot = kit.snapshot().expect("graph faults close both services");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 2);
    assert_eq!(points["operators.prepare"].calls, 2);
    let graph = &points["ryo_operators::prepare::concepts::graph_binding::service::build_graph"];
    assert_eq!(graph.calls, 2);
    assert_eq!(graph.outcomes["Failed"], 2);
}

#[test]
fn graph_keeps_resolved_inputs_only_when_the_projection_itself_failed() {
    let words = crate::kernel_fixture::symbols(Off);
    let mut symbols = words.layer(&FrozenDictionary::default());
    let kernels = crate::test_worker::kernels(words.clone(), Off);
    let demands = crate::prepare::concepts::demands::factory::new(words, Off);
    let service = super::factory::new(
        kernels,
        demands,
        crate::run_factory::relation_catalog(Off),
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
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, supplied[0], shape.clone());
    for inputs in [&supplied, &absent] {
        let _node = builder.node(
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
        Some(OperatorFault::NoColumnNamed(Box::new(
            crate::operator_catalog::errors::NoColumnNamedFault {
                name: requested,
                shape
            }
        )))
    );
    assert_eq!(missing.source_shapes, []);
    assert_eq!(missing.fault, Some(OperatorFault::MissingInput));
}

#[test]
fn binding_rejects_a_dangling_output_and_accepts_its_declared_producer() {
    let words = crate::kernel_fixture::symbols(Off);
    let kernels = Recorder::default();
    let demands = Recorder::default();
    check(
        &super::factory::new(
            crate::test_worker::kernels(
                words.clone(),
                ScanRecorder {
                    scope: "graph binding",
                    events: kernels.clone(),
                },
            ),
            crate::prepare::concepts::demands::factory::new(words.clone(), demands.clone()),
            crate::run_factory::relation_catalog(Off),
            Off,
        ),
        &words,
    );
    // Both direct shape requests and the valid graph use the selected kernel.
    assert_eq!(
        kernels,
        Calls(
            "ryo_operators::operator_catalog::concepts::operator_bindings::service::shape_of",
            3
        )
    );
    assert_eq!(
        demands,
        Calls(
            "ryo_operators::prepare::concepts::demands::service::collect_demands",
            2
        )
    );
}

fn check(service: &impl GraphBindingServicePort, words: &impl InternServicePort) {
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut symbols = words.layer(&FrozenDictionary::default());
    let projection = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["id".to_owned().into()],
    });
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    assert_eq!(
        service.kernels().shape_of(&projection, &[&shape]),
        Ok(shape.clone())
    );
    assert_eq!(
        service.kernels().shape_of(&projection, &[]),
        Err(OperatorFault::MissingInput)
    );
    let source_shape = Shape::from(vec![
        ShapeColumn {
            name: "other".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
    ]);
    let summary = StepSummary {
        gate: Gate::AllOf(InputSet(Box::new([0.into()]))),
        fails: RowFailure::Never,
        columns: Box::new([ColumnOrigin::Input {
            input: 0.into(),
            column: 1.into(),
        }]),
        tests: Box::new([]),
    };
    assert_eq!(
        service.demands().describe(
            &projection,
            &[&source_shape],
            &shape,
            StepScope::PerFile,
            &mut symbols
        ),
        summary
    );
    let mut empty = PreparedProgram::default();
    let mut program = LogicalProgram::default();
    let empty_faults = AdmissionFaults::default();
    assert_eq!(
        service
            .demands()
            .collect_demands(&mut empty, &program, &empty_faults),
        Ok(())
    );
    builder.emit(&mut program, 0.into(), 0.into(), 0.into());
    assert_eq!(
        service
            .demands()
            .collect_demands(&mut empty, &program, &empty_faults),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service
            .build_graph(&program, &mut symbols)
            .map(|value| EmissionMode::from(&value)),
        Err(OperatorFault::WrongOperation)
    );
    let source = PlanInput::Relation(0.into());
    let inputs = [source];
    let call = OperatorCall::Base(0.into());
    builder.input(
        &mut program,
        source,
        Shape::from(vec![ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        }]),
    );
    let _node = builder.node(
        &mut program,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    assert_eq!(
        service
            .build_graph(&program, &mut symbols)
            .map(|value| EmissionMode::from(&value)),
        Ok(EmissionMode::Declared)
    );
}
