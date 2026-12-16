use super::super::super::interface::PrefixExpandServicePort;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::{Chains, StepResult, Unions};
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::{prefix_anchors, prefix_fields, prefix_predicates};
use crate::prepare::types::PlanInput;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::ops::Index;

#[test]
fn projection_needs_a_compiled_source() {
    check(&super::super::super::factory::new(
        Off,
        ryo_symbols::factory::new(Off),
        prefix_predicates::factory::new(Off),
        prefix_anchors::factory::new(Off, prefix_fields::factory::new(Off)),
    ));
}

fn check(service: &impl PrefixExpandServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    let work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (
                &OperatorCall::Base(0.into()),
                &[PlanInput::Relation(0.into())],
            ),
            (
                &OperatorCall::Project(ProjectArguments {
                    from: 0.into(),
                    columns: vec!["id".to_owned().into()],
                }),
                &[PlanInput::Node(0.into())],
            ),
        ],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let mut compiler = PrefixCompiler::default();
    let dictionary = &work.context.dictionary;
    let chains = [Some(chain.clone())];
    assert_eq!(
        service.compile_unary_step(
            bound,
            0.into(),
            Chains(&chains),
            Unions::default(),
            dictionary,
            &mut compiler
        ),
        Lowering::Compiled(StepResult::Single(Box::new(chain)))
    );
    assert_eq!(
        service.compile_unary_step(
            bound,
            0.into(),
            Chains::default(),
            Unions::default(),
            dictionary,
            &mut compiler
        ),
        Lowering::Declined
    );
}
