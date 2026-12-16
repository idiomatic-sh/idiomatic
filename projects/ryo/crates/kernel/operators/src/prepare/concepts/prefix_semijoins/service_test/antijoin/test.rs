use super::super::super::interface::PrefixSemijoinsServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::Chains;
use crate::prepare::concepts::prefix::schema::CompiledExpr;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, ExistentialCheck, Lowering, NodeCheck, PrefixAtom, PrefixMaterializeMode,
    PrefixReg,
};
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_patterns;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::concepts::prefix_probes;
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
fn antijoin_with_a_union_excludes_each_right_branch() {
    let words = ryo_symbols::factory::new(Off);
    check(&super::super::super::factory::new(
        Off,
        prefix_patterns::factory::new(
            Off,
            words,
            prefix_predicates::factory::new(Off),
            prefix_fields::factory::new(Off),
        ),
        prefix_probes::factory::new(Off),
    ));
}

fn check(service: &impl PrefixSemijoinsServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let args = AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["id".to_owned().into()],
        right_on: vec!["id".to_owned().into()],
    };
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
        [source, PlanInput::Relation(1.into())],
        &[shape.clone(), shape.clone()],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let mut branches = [10_u64, 21].map(|kind| {
        let mut branch =
            Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
        branch.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        branch
    });
    let mut excluded =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    excluded.checks.push(ExistentialCheck {
        host: PrefixReg(0),
        polarity: CheckPolarity::NotExists,
        host_cond: NodeCheck {
            required_kinds: Box::new([LiteralWord(10)]),
            ..NodeCheck::default()
        },
        steps: Box::new([]),
    });
    assert_eq!(
        service.compile_antijoin_union(
            work.plan.as_ref(),
            bound,
            &args,
            Chains(&[]),
            &branches[..1]
        ),
        Lowering::Compiled(excluded)
    );
    assert_eq!(
        service.compile_antijoin_union(work.plan.as_ref(), bound, &args, Chains(&[]), &[]),
        Lowering::Declined
    );
    let attempt = |inputs: &[_]| {
        Option::<ChainState>::from(service.compile_antijoin_union(
            work.plan.as_ref(),
            bound,
            &args,
            Chains(&[]),
            inputs,
        ))
    };
    let result = attempt(&branches).expect("one anti-probe per union branch");
    assert_eq!(result.checks.len(), 2_usize);
    for (check, kind) in result.checks.iter().zip([10_u64, 21]) {
        assert_eq!(check.polarity, CheckPolarity::NotExists);
        assert_eq!(check.host, PrefixReg(0));
        assert_eq!(check.host_cond.required_kinds.as_ref(), [LiteralWord(kind)]);
        assert!(check.steps.is_empty());
    }
    branches[1].mode = PrefixMaterializeMode::Fallback;
    assert!(attempt(&branches).is_none());
}
