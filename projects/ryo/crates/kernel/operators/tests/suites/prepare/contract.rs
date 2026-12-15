//! Refusals belong to emitted rules whose source shapes cannot be resolved.
use instrumentation::Off;
use ryo_operators as ops;
use ryo_operators::prepare::service as plan;
use ryo_operators::{
    operator_catalog::types::OperatorCall, operator_catalog::types::ProjectArguments,
    prepare::interface::PrepareServicePort as _, prepare::types::Demand,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

#[test]
fn missing_relation_refuses_its_consumers_without_losing_an_independent_rule() {
    let words = ryo_symbols::factory::new(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let prepare = ryo_operators::prepare::factory::new(
        crate::builder::kernels(words.clone(), Off),
        words,
        crate::builder::relation_catalog(Off),
        Off,
    );
    let mut logical = plan::logical_program();
    let source = PlanInput::Relation(3.into());
    let expected = crate::operations::schema();
    plan::input(&mut logical, source, expected.clone());
    let missing = OperatorCall::Base(4.into());
    let good = OperatorCall::Base(3.into());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["id".to_owned().into()],
    });
    let bad_input = [PlanInput::Relation(4.into())];
    let via_bad = [PlanInput::Node(0.into())];
    let declared = [source];
    for (rule, call, inputs) in [
        (7_u32, &missing, &bad_input),
        (19, &good, &declared),
        (31, &project, &via_bad),
    ] {
        let id = plan::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
        plan::emit(&mut logical, rule.into(), id, 0.into());
    }
    let bound = prepare
        .prepare(&logical, &[], &mut dictionary)
        .expect("structurally valid graph");
    assert_eq!(plan::node_count(&bound), 3_usize.into());
    assert_eq!(plan::shape(&bound, 1.into()), &expected);
    let refused = plan::refused(&bound);
    assert_eq!(refused.len(), 2_usize);
    for (actual, rule) in refused.iter().zip([7_u32, 31]) {
        assert_eq!(actual.rule, rule.into());
        assert!(matches!(
            actual.fault,
            ops::operator_catalog::errors::OperatorFault::MissingInput
        ));
        assert!(plan::rule_demands(&bound, actual.rule).is_empty());
    }
    for demands in [plan::rule_demands(&bound, 19.into()), plan::demands(&bound)] {
        assert_eq!(demands.len(), 1_usize);
        assert_eq!(demands[0].input, 3.into());
        let Demand::Columns(columns) = &demands[0].demand else {
            panic!("expected a physical column demand")
        };
        assert_eq!(
            columns.0.iter().copied().map(u32::from).collect::<Vec<_>>(),
            (0..10).collect::<Vec<_>>()
        );
    }
}
