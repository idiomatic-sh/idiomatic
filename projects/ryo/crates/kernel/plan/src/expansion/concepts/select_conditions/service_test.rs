//! Unit tests for scalar expression, filter, and projection lowering.
use super::interface::SelectConditionsServicePort;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::lower_fixture;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use hashbrown::HashMap;
use instrumentation::Off;
use ryo_operators::compare::types::PlanExpression;

use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Columns;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_syntax::types::Joining;
use ryo_ryoql::query_syntax::types::Renaming;

#[test]
fn joined_select_conjoins_keys_and_an_unfiltered_source_matches_every_row() {
    let pack = lower_fixture::single_pack(
        "two",
        r#"let j = select l.id, l.file, l.span from "syntax-tree" as l join "syntax-tree" as r on l.id = r.id; emit j subject file key(span);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("parsed join")
    };
    let Expression::Select(select) = &parsed.as_ref().steps[0].expression else {
        panic!("select")
    };
    let mut select = select.clone();
    let Joining::Joined(join) = &mut select.join else {
        panic!("join")
    };
    join.on.push(join.on[0].clone());
    let owner = super::factory::new(Off);
    let params = HashMap::new();
    assert!(
        matches!(owner.lower_select_condition(&select,&params),Ok(RowCondition::Tested(condition)) if matches!(condition.as_ref(),PlanExpression::And(_)))
    );
    select.join = Joining::Alone;
    assert_eq!(
        owner.lower_select_condition(&select, &params),
        Ok(RowCondition::Every)
    );
}

#[test]
fn unbound_parameter_closes_the_condition_measurement() {
    let log = TestEventLog::default();
    check(&super::factory::new(TestEventLog::clone(&log)), &log);
}
fn check(owner: &impl SelectConditionsServicePort, log: &TestEventLog) {
    let pack = lower_fixture::single_pack(
        "r0",
        r#"let hits = select 1 as ordinal, id, file, span from "syntax-tree" where kind = $missing; emit hits subject file key(span);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected parsed root")
    };
    let Expression::Select(select) = &parsed.as_ref().steps[0].expression else {
        panic!("expected select")
    };

    let point = "ryo_plan::expansion::concepts::filters::service::lower_select_condition";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.all_conditions(std::iter::empty()),
        RowCondition::Every
    );
    let params = HashMap::new();
    let missing = PlanLoweringError::UnknownParameter(WrittenText::from(String::from("missing")));
    assert_eq!(owner.lower_select_condition(select, &params), Err(missing));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let mut simple = select.clone();
    simple.filters.clear();
    assert_eq!(
        owner.lower_select_condition(&simple, &params),
        Ok(RowCondition::Every)
    );
    assert_eq!(
        owner.lower_selected_columns(&Columns::Every, &params),
        Ok(SelectedColumns::All)
    );
    let Columns::Listed(items) = &mut simple.columns else {
        panic!("explicit projection")
    };
    items[0].rename = Renaming::Unchanged;
    assert_eq!(
        owner.lower_selected_columns(&simple.columns, &params),
        Err(PlanLoweringError::UnnamedColumn)
    );
    let empty = ArgumentValue::List(Vec::new());
    assert_eq!(
        owner.lower_constant(&empty, &params),
        Ok(PlanConstant::List(Vec::new()))
    );
    let request = lower_fixture::single_pack(
        "missing",
        "let p = project(from=x,columns=$omitted); emit p subject file key(span);",
    );
    let RuleProgram::Parsed(root) = &request.rules[0].program else {
        panic!("parsed call")
    };
    let Expression::Call(call) = &root.as_ref().steps[0].expression else {
        panic!("project call")
    };
    let err = PlanLoweringError::UnknownParameter(WrittenText::from(String::from("omitted")));
    assert_eq!(
        owner.lower_constant(&call.arguments[1].value, &params),
        Err(err)
    );
}
