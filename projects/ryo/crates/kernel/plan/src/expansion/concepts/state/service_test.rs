//! Unit tests for expansion state helpers and hash-consed step appending.
use super::interface::StateServicePort;
use super::types::{FragmentAlias, ModuleRef};
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::lower_fixture;
use crate::expansion::concepts::pack;
use crate::expansion::concepts::pack::interface::PackServicePort as _;
use crate::expansion::concepts::state::types::{ProgramScope, StepBinding, StepLookup};
use crate::expansion::interface::ExpandRequest;
use crate::expansion::types::ExpandedFailure;
use crate::expansion::types::StepHash;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use instrumentation::Off;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::RelationLookup;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_table::table::schema::Shape;
use std::hash::BuildHasher as _;

#[test]
fn prepare_rule_scope_refuses_a_missing_parameter_before_executing_statements() {
    let pack = lower_fixture::single_pack(
        "r0",
        "param wanted: string; let n = select id, file, span from \"syntax-tree\" where kind = $wanted; emit n subject file key(span);",
    );
    let rule = &pack.rules[0];
    let RuleProgram::Parsed(parsed) = &rule.program else {
        panic!("expected parsed root")
    };
    let log = TestEventLog::default();
    let scopes = super::factory::new(log.clone());
    let point = "ryo_plan::expansion::concepts::state::service::prepare_rule_scope";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert!(
        matches!(scopes.prepare_rule_scope(rule,parsed.as_ref()),Err(ExpandedFailure::Lowering(PlanLoweringError::NotGiven(name))) if name.as_ref()=="wanted")
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn rule_scopes_resolve_imports_and_require_parameters() {
    check(&super::factory::new(Off));
}
fn check(service: &(impl StateServicePort + Clone)) {
    let pack = lower_fixture::single_pack(
        "imports",
        r#"import f from "frag"; let n = select id, file, span from "syntax-tree"; emit n subject file key(span);"#,
    );
    let rule = &pack.rules[0];
    let RuleProgram::Parsed(parsed) = &rule.program else {
        panic!("parsed imports")
    };
    let mut expected = ProgramScope::default();
    let _previous = expected
        .imports
        .insert(FragmentAlias("f"), ModuleRef("frag"));
    assert_eq!(service.import_scope(&parsed.as_ref().imports), expected);
    assert_eq!(
        service.prepare_rule_scope(rule, parsed.as_ref()),
        Ok(expected)
    );
    let mut scope = ProgramScope::default();
    let _step = scope
        .steps
        .insert(StepBinding("nodes"), StepNumber::from(3_usize));
    assert_eq!(
        service.lookup_step(&scope, StepBinding("nodes")),
        Ok(StepNumber::from(3_usize))
    );
    let unknown = PlanLoweringError::UnknownStep(WrittenText::from(String::from("missing")));
    assert_eq!(
        service.lookup_step(&scope, StepBinding("missing")),
        Err(unknown)
    );

    let request = ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let mut graph =
        pack::factory::new(Off, service.clone()).begin_pack(&request, RelationLookup::NotARelation);
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    let hash = StepHash(graph.hasher.hash_one(&call));
    assert_eq!(
        service.inspect_step(&graph, &call),
        StepLookup::Vacant(hash)
    );
    assert_eq!(
        service.record_admitted_step(
            &mut graph,
            hash,
            call.clone(),
            StepInputs(Vec::new()),
            Shape::from(Vec::new()),
            super::types::ExpansionBaseUses(Vec::new())
        ),
        StepNumber::from(0_usize)
    );
    assert_eq!(
        service.inspect_step(&graph, &call),
        StepLookup::Admitted(StepNumber::from(0_usize))
    );
    assert_eq!(graph.steps.0.calls, [call]);
    let missing = lower_fixture::single_pack(
        "requires",
        r#"param kind: string; let n = select id, file, span from "syntax-tree" where kind = $kind; emit n subject file key(span);"#,
    );
    let required = &missing.rules[0];
    let RuleProgram::Parsed(parameter_program) = &required.program else {
        panic!("parsed rule with a required parameter")
    };
    let error = ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
        String::from("kind"),
    )));
    assert_eq!(
        service.prepare_rule_scope(required, parameter_program.as_ref()),
        Err(error)
    );
}
