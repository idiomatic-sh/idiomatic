//! Unit tests for filter conditions, scalar operand typing, and vocabulary checks.

use crate::cases::{check_query, typing_state};
use crate::typing::concepts::checks::service::open_col;
use crate::typing::concepts::conditions::service::ConditionTypes;
use crate::typing::types::ArgWord;
use ryo_ryoql::Expression;
use ryo_table::CellKind;

#[test]
fn check_conditions_accepts_text_equality_and_refuses_kind_mismatch() {
    let log = crate::cases::TestEventLog::default();
    let owner = ConditionTypes::new(log.clone());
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
    assert!(matches!(err, crate::TypingError::KindMismatch { .. }));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 2);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 2);
}
