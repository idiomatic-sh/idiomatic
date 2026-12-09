//! Verify logical graph binding resolves shapes, demands, and recipes.
use super::service::program;
use crate::compare::service::CompareService;
use crate::kernels::service::KernelsService;
use crate::prepare::service::{emit, input, logical_program, node, shape};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::{KernelPrepare as _, OperatorCall, ProjectArguments};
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
    let mut symbols = layer(&FrozenDictionary::default());
    let prepared = program(
        &logical,
        &[],
        &mut symbols,
        &|graph, id, shapes, words, syms| kernels.prepare(graph, id, shapes, words, syms),
    )
    .expect("logical graph binds");
    assert_eq!(
        ryo_table::table::service::columns(shape(&prepared, n)).len(),
        1
    );
}
