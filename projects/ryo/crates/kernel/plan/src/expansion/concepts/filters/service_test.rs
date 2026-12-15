//! Unit tests for scalar expression, filter, and projection lowering.
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::filters::service as filters;
use crate::expansion::concepts::filters::service::SelectConditions;
use crate::expansion::concepts::state::types::{AliasText, ColumnText};
use crate::lower::types::PlanLoweringError;
use crate::lower_fixture;
use ryo_operators::PlanExpression;
use ryo_ryoql::{Expression, RuleProgram};

#[test]
fn fold_expressions_combines_aliased_columns_with_and() {
    let left = filters::aliased_col(ColumnText("id"), AliasText("l"));
    let right = filters::aliased_col(ColumnText("id"), AliasText("r"));
    assert!(super::service::fold_expressions(Vec::new(), PlanExpression::And).is_none());
    let combined = filters::fold_expressions(vec![left, right], PlanExpression::And)
        .expect("combined expression");
    assert!(matches!(combined, PlanExpression::And(_)));
}

#[test]
fn unbound_parameter_closes_the_condition_measurement() {
    let pack = lower_fixture::single_pack(
        "r0",
        r#"let hits = select id, file, span from "syntax-tree" where kind = $missing; emit hits subject file key(span);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected parsed root")
    };
    let Expression::Select(select) = &parsed.as_ref().steps[0].expression else {
        panic!("expected select")
    };
    let log = TestEventLog::default();
    let owner = SelectConditions::new(log.clone());
    let point = "ryo_plan::expansion::concepts::filters::service::lower_select_condition";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert!(
        matches!(owner.lower_select_condition(select,&hashbrown::HashMap::new()),Err(PlanLoweringError::UnknownParameter(name)) if name.as_ref()=="missing")
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
