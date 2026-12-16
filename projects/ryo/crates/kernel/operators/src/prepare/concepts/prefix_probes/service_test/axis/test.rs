use super::super::super::interface::PrefixProbesServicePort;
use crate::prepare::concepts::prefix::schema::ChainLink;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::types::NodeCheck;
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, Lowering, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::{
    operands::types::Direction, operands::types::ExistsMark,
    operator_catalog::types::AxisArguments, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::ops::Index;

#[test]
fn child_axis_adds_a_related_id_and_deep_axis_falls_back() {
    check(&super::super::super::factory::new(Off));
}

fn check(service: &impl PrefixProbesServicePort) {
    let nodes = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let edges = Shape::from(
        ["parent", "child"]
            .map(|name| ShapeColumn {
                name: name.to_owned().into(),
                kind: CellKind::Node,
            })
            .to_vec(),
    );
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let link = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxChild,
        slot: 1.into(),
        form: TreeForm::Edges,
        columns: &[],
    });
    let mut args = AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: Direction::Child,
        exists: ExistsMark::Unmarked,
    };
    let work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Axis(args),
        [source, link, source],
        &[nodes.clone(), edges],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let mut expected =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &nodes)).unwrap();
    expected.edges_rel = Some(1.into());
    expected.regs.push(expected.regs[0].clone());
    expected.links.push(ChainLink::Axis {
        from: PrefixReg(0),
        related: PrefixReg(1),
        direction: AxisPatternDir::Child,
        domain: NodeCheck::default(),
        exists: ExistsMark::Unmarked,
    });
    expected.output_cols = Box::new([
        PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id),
        PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id),
    ]);
    assert_eq!(
        service.compile_axis(work.plan.as_ref(), bound, &args, Chains(&[])),
        Lowering::Compiled(expected)
    );
    args.direction = Direction::Deep;
    assert_eq!(
        service.compile_axis(work.plan.as_ref(), bound, &args, Chains(&[])),
        Lowering::Declined
    );
}
