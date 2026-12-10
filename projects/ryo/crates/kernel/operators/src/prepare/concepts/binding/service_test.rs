//! Verify logical graph binding resolves shapes, demands, and recipes.
use super::service::build_graph;
use crate::compare::service::CompareService;
use crate::kernels::service::KernelsService;
use crate::prepare::interface::Prepare as _;
use crate::prepare::service::{PrepareService, emit, input, logical_program, node, shape};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::{OperatorCall, ProjectArguments};
use instrumentation::Off;
use ryo_symbols::{FrozenDictionary, intern::service::layer};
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
    let kernels = KernelsService::new(CompareService::new(Off), Off);
    let prepare = PrepareService::new(kernels, Off);
    let mut symbols = layer(&FrozenDictionary::default());
    let skeleton = build_graph(&logical, &mut symbols).expect("graph builds");
    assert_eq!(skeleton.as_ref().nodes.len(), 1);
    let prepared = prepare
        .prepare(&logical, &[], &mut symbols)
        .expect("logical graph binds");
    assert_eq!(
        ryo_table::table::service::columns(shape(&prepared, n)).len(),
        1
    );
}
