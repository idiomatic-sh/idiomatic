//! Refusals belong to emitted rules whose source shapes cannot be resolved.
use instrumentation::Off;
use ryo_operators as ops;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::prepare::types::RuleDemands;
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
    let words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let prepare = crate::run_factory::planner(
        crate::run_factory::kernels(words.clone(), Off),
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words, Off),
        Off,
    );
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let source = PlanInput::Relation(3.into());
    let expected = crate::operations::schema();
    builder.input(&mut logical, source, expected.clone());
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
        let id = builder.node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut logical, rule.into(), id, 0.into());
    }
    let bound = prepare
        .prepare(&logical, &[], &mut dictionary)
        .expect("structurally valid graph");
    assert_eq!(PreparedOverview::from(&bound).node_count, 3_usize.into());
    assert_eq!(PreparedNode::from((&bound, 1.into())).shape, &expected);
    let refused = PreparedOverview::from(&bound).refused;
    assert_eq!(refused.len(), 2_usize);
    for (actual, rule) in refused.iter().zip([7_u32, 31]) {
        assert_eq!(actual.rule, rule.into());
        assert!(matches!(
            actual.fault,
            ops::operator_catalog::errors::OperatorFault::MissingInput
        ));
        assert!(RuleDemands::from((&bound, actual.rule)).0.is_empty());
    }
    for demands in [
        RuleDemands::from((&bound, 19.into())).0,
        PreparedOverview::from(&bound).demands,
    ] {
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
