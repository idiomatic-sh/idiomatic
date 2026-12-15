//! Unit tests for filter conditions, scalar operand typing, and vocabulary checks.

use super::interface::ConditionsServicePort;
use crate::cases::check_query;
use crate::lower::service_test::lower_fixture::typing_state;
use crate::typing::concepts::checks::service::open_col;
use crate::typing::types::ArgWord;
use ryo_ryoql::Expression;
use ryo_table::table::types::CellKind;

#[test]
fn check_conditions_accepts_text_equality_and_refuses_kind_mismatch() {
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log);
    let point = "ryo_plan::typing::concepts::conditions::service::check_conditions";
    let fields = vec![open_col(ArgWord(String::from("kind")), CellKind::Symbol)];
    let ok = check_query(
        "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
         emit n subject \"file\" key(\"span\");",
    );
    let ok_state = typing_state(&ok);
    let Expression::Select(ok_select) = &ok.linked.steps[0].expression else {
        panic!("expected select");
    };
    owner
        .check_conditions(&ok_state, &[], &fields, &[], &[])
        .expect("no filters");
    assert_eq!(crate::cases::count_enters(&log.events(), point), 0);
    owner
        .check_conditions(&ok_state, &ok_select.filters, &fields, &[], &[])
        .expect("valid condition");

    let bad = check_query(
        "let n = select id, file, span from \"syntax-tree\" where kind = 42;\n\
         emit n subject \"file\" key(\"span\");",
    );
    let bad_state = typing_state(&bad);
    let Expression::Select(bad_select) = &bad.linked.steps[0].expression else {
        panic!("expected select");
    };
    let err = owner
        .check_conditions(&bad_state, &bad_select.filters, &fields, &[], &[])
        .expect_err("kind mismatch");
    assert!(matches!(
        err,
        crate::typing::errors::TypingError::KindMismatch { .. }
    ));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 2);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 2);
}

#[test]
fn conditions_contract() {
    check(&super::factory::new(&instrumentation::Off));
}

fn check(service: &impl ConditionsServicePort) {
    use crate::typing::types::OperandKind;
    use ryo_ryoql::{Condition, WrittenOperand};
    let query = check_query(
        r#"let n = select file, span from "syntax-tree" where lower(kind) = "text";
emit n subject file key(span);"#,
    );
    let state = typing_state(&query);
    let Expression::Select(select) = &query.linked.steps[0].expression else {
        panic!("expected select")
    };
    let Condition::Test(filter) = &select.filters[0] else {
        panic!("expected filter")
    };
    let WrittenOperand::Function(applied) = &filter.left else {
        panic!("expected function")
    };
    let fields = [open_col(ArgWord("kind".to_owned()), CellKind::Symbol)];
    let missing = crate::typing::errors::TypingError::UnknownColumn {
        name: crate::lower::types::WrittenText::from("kind".to_owned()),
        span: state.span,
    };
    assert_eq!(
        service.type_operand(&state, &applied.arguments[0], &fields, &[], &[]),
        Ok(OperandKind::Column(CellKind::Symbol))
    );
    assert_eq!(
        service.type_operand(&state, &applied.arguments[0], &[], &[], &[]),
        Err(missing.clone())
    );
    assert_eq!(
        service.type_applied(&state, applied, &fields, &[], &[]),
        Ok(OperandKind::Text)
    );
    assert_eq!(
        service.type_applied(&state, applied, &[], &[], &[]),
        Err(missing.clone())
    );
    assert_eq!(
        service.check_conditions(&state, &select.filters, &fields, &[], &[]),
        Ok(())
    );
    assert_eq!(
        service.check_conditions(&state, &select.filters, &[], &[], &[]),
        Err(missing)
    );
}
