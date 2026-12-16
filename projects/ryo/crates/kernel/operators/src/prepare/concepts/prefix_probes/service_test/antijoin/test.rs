use super::super::super::interface::PrefixProbesServicePort;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::types::NodeCheck;
use crate::prepare::concepts::prefix::types::{AntijoinRegPair, ExistentialCheck};
use crate::prepare::concepts::prefix::types::{CheckPolarity, Lowering, PrefixReg};
use crate::{
    operator_catalog::types::AntijoinArguments, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::ops::Index;

#[test]
fn antijoin_accepts_a_shared_id_key_and_declines_unrelated_columns() {
    check(&super::super::super::factory::new(Off));
}

fn check(service: &impl PrefixProbesServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["id".to_owned().into()],
        right_on: vec!["id".to_owned().into()],
    };
    let unknown = AntijoinArguments {
        right_on: vec!["missing".to_owned().into()],
        ..args.clone()
    };
    let shared = AntijoinRegPair {
        host: PrefixReg(0),
        rhs: PrefixReg(0),
    };
    assert_eq!(
        service.resolve_antijoin_pair(&chain, &chain, &shape, &shape, &args),
        Lowering::Compiled(shared)
    );
    assert_eq!(
        service.resolve_antijoin_pair(&chain, &chain, &shape, &shape, &unknown),
        Lowering::Declined
    );
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let work = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Antijoin(args.clone()),
        [source, source],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let mut expected = chain;
    expected.checks.push(ExistentialCheck {
        host: PrefixReg(0),
        polarity: CheckPolarity::NotExists,
        host_cond: NodeCheck::default(),
        steps: Box::new([]),
    });
    assert_eq!(
        service.compile_antijoin(work.plan.as_ref(), bound, &args, Chains(&[])),
        Lowering::Compiled(expected)
    );
    assert_eq!(
        service.compile_antijoin(work.plan.as_ref(), bound, &unknown, Chains(&[])),
        Lowering::Declined
    );
}
