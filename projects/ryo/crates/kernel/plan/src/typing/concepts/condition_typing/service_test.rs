//! Unit tests for filter conditions, scalar operand typing, and vocabulary checks.
use super::interface::ConditionTypingServicePort;
use crate::cases;
use crate::cases::TestEventLog;
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::lower::errors::WrittenText;
use crate::typing::concepts::checks::interface::ChecksServicePort as _;

use crate::typing::errors::TypingError;
use crate::typing::types::{ArgWord, OperandKind};
use instrumentation::Off;
use ryo_ryoql::query_syntax::types::Condition;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_syntax::types::WrittenOperand;
use ryo_table::table::types::CellKind;

#[test]
fn check_conditions_accepts_text_equality_and_refuses_kind_mismatch() {
    let log = TestEventLog::default();
    let owner = super::factory::new(setup::checks(log.clone()), log.clone());
    let point = "ryo_plan::typing::concepts::condition_typing::service::check_conditions";
    let fields = vec![setup::checks(Off).open_col(ArgWord(String::from("kind")), CellKind::Symbol)];
    let ok = cases::check_query(
        "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\n\
         emit n subject \"file\" key(\"span\");",
    );
    let ok_state = lower_fixture::typing_state(&ok);
    let Expression::Select(ok_select) = &ok.linked.steps[0].expression else {
        panic!("expected select");
    };
    owner
        .check_conditions(&ok_state, &[], &fields, &[], &[])
        .expect("no filters");
    assert_eq!(cases::count_enters(&log.events(), point), 0);
    owner
        .check_conditions(&ok_state, &ok_select.filters, &fields, &[], &[])
        .expect("valid condition");

    let bad = cases::check_query(
        "let n = select id, file, span from \"syntax-tree\" where kind = 42;\n\
         emit n subject \"file\" key(\"span\");",
    );
    let bad_state = lower_fixture::typing_state(&bad);
    let Expression::Select(bad_select) = &bad.linked.steps[0].expression else {
        panic!("expected select");
    };
    let err = owner
        .check_conditions(&bad_state, &bad_select.filters, &fields, &[], &[])
        .expect_err("kind mismatch");
    assert!(matches!(err, TypingError::KindMismatch { .. }));
    assert_eq!(cases::count_enters(&log.events(), point), 2);
    assert_eq!(cases::count_leaves(&log.events(), point), 2);
}

#[test]
fn conditions_contract() {
    check(&super::factory::new(setup::checks(Off), Off));
}

fn check(service: &impl ConditionTypingServicePort) {
    let query = cases::check_query(
        r#"let n = select file, span from "syntax-tree" where lower(kind) = "text";
emit n subject file key(span);"#,
    );
    let state = lower_fixture::typing_state(&query);
    let Expression::Select(select) = &query.linked.steps[0].expression else {
        panic!("expected select")
    };
    let Condition::Test(filter) = &select.filters[0] else {
        panic!("expected filter")
    };
    let WrittenOperand::Function(applied) = &filter.left else {
        panic!("expected function")
    };
    let fields = [setup::checks(Off).open_col(ArgWord("kind".to_owned()), CellKind::Symbol)];
    let missing = TypingError::UnknownColumn {
        name: WrittenText::from("kind".to_owned()),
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
