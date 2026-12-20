//! Unit tests for statement and memoized fragment lowering.

use super::interface::FragmentStatementsServicePort;
use crate::arguments::types::ArgKeyRef;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::cases_test::lower_fixture::pack_rule;
use crate::expansion::concepts::select_conditions;
use crate::expansion::concepts::state;
use crate::expansion::concepts::state::types::ModuleRef;
use crate::expansion::concepts::state::types::{
    FragmentInstance, ModuleId, ProgramScope, StepBinding,
};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::ExpandedFailure;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::lower::types::PackPrograms;
use instrumentation::Off;

use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::ParameterName;
use ryo_operators::steps::types::StepNumber;

use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Expression;

#[test]
fn lowering_inlines_and_memoizes_imported_fragment_calls() {
    let fragment = "input src: relation<id: node, file: file, span: span>;\n\
                    output relation<id: node, file: file, span: span>;\n\
                    let kept = select id, file, span from src;\n\
                    return kept;";
    let rule = "import f from \"frag\";\n\
                let base = select id, file, span from \"syntax-tree\";\n\
                let a = f(src=base);\n\
                let b = f(src=base);\n\
                let both = union(left=a, right=b);\n\
                emit both subject \"file\" key(\"span\");";
    let fragments = lower_fixture::parse_modules(&[("frag", fragment)]);
    let _found = super::factory::new(
        Off,
        select_conditions::factory::new(Off),
        state::factory::new(Off),
    )
    .lookup_fragment(fragments.as_ref(), ModuleRef("frag"))
    .expect("frag present");

    let pack = PackPrograms {
        rules: vec![pack_rule(0, "r0", rule)],
        fragments,
    };
    let ops = setup::operators(Off);
    let log = TestEventLog::default();
    let owner = setup::expansion(setup::relations(Off), ops, log.clone());
    let point = "ryo_plan::expansion::concepts::statements::service::build_fragment_scope";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expanded = owner.expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert_eq!(
        count_enters(&log.events(), point),
        1,
        "the repeated invocation must hit the memoized step"
    );
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(expanded.unplanned, []);
    assert!(expanded.steps[..].len() >= 3);
}

#[test]
fn fragment_scope_distinguishes_missing_and_unbound_arguments() {
    check(&super::factory::new(
        Off,
        select_conditions::factory::new(Off),
        state::factory::new(Off),
    ));
}
fn check(service: &impl FragmentStatementsServicePort) {
    let modules = lower_fixture::parse_modules(&[(
        "frag",
        "input src: relation<id: node, file: file, span: span>; param wanted: string; output relation<id: node, file: file, span: span>; let kept = select id, file, span from src; return kept;",
    )]);
    let fragment = modules.as_ref().0.values().next().expect("fragment");
    assert_eq!(
        service.lookup_fragment(modules.as_ref(), ModuleRef("frag")),
        Ok(fragment)
    );
    assert_eq!(
        service.lookup_fragment(modules.as_ref(), ModuleRef("lib/frag")),
        Ok(fragment)
    );
    let unknown = ExpandedFailure::Lowering(PlanLoweringError::UnknownFragment(WrittenText::from(
        String::from("missing"),
    )));
    assert_eq!(
        service.lookup_fragment(modules.as_ref(), ModuleRef("missing")),
        Err(unknown)
    );
    let pair = lower_fixture::single_pack(
        "named",
        "let j = f(wanted=[]); emit j subject file key(span);",
    );
    let RuleProgram::Parsed(program) = &pair.rules[0].program else {
        panic!("expected named call")
    };
    let Expression::Call(named) = &program.as_ref().steps[0].expression else {
        panic!("named call")
    };
    let value = ArgumentValue::List(Vec::new());
    assert_eq!(
        service.require_named_arg(&named.arguments, ArgKeyRef("wanted")),
        Ok(&value)
    );
    let missing = ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
        String::from("other"),
    )));
    assert_eq!(
        service.require_named_arg(&named.arguments, ArgKeyRef("other")),
        Err(missing)
    );
    let instance = FragmentInstance {
        fragment: ModuleId(String::from("frag")),
        inputs: vec![StepNumber::from(2_usize)],
        values: vec![PlanConstant::Absent],
    };
    let mut expected = ProgramScope::default();
    let _previous = expected
        .steps
        .insert(StepBinding("src"), StepNumber::from(2_usize));
    let _parameter = expected.parameters.insert(
        ParameterName::from(String::from("wanted")),
        PlanConstant::Absent,
    );
    assert_eq!(service.build_fragment_scope(fragment, &instance), expected);
    let caller = ProgramScope::default();
    assert_eq!(
        service.lower_fragment_parameters(fragment, &[], &caller),
        Ok(super::types::FragmentParameters(vec![PlanConstant::Absent]))
    );
    let pack = lower_fixture::single_pack(
        "missing",
        "let j = f(wanted=$absent); emit j subject file key(span);",
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("parsed call")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("call")
    };
    let error = ExpandedFailure::Lowering(PlanLoweringError::UnknownParameter(WrittenText::from(
        String::from("absent"),
    )));
    assert_eq!(
        service.lower_fragment_parameters(fragment, &call.arguments, &caller),
        Err(error)
    );
}
