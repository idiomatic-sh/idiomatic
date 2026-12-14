//! Unit tests for regex-backed `source-matches` and `replace` typing.

use super::interface::PatternsServicePort as _;
use crate::cases::{check_query, typing_state};
use crate::typing::concepts::select::interface::SelectServicePort as _;
use ryo_ryoql::Expression;

#[test]
fn type_replace_accepts_valid_regex_and_refuses_invalid_regex() {
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log);
    let point = "ryo_plan::typing::concepts::patterns::service::type_replace";
    let ok = check_query(
        "let n = select id, text, file, span from \"syntax-tree\";\n\
         let r = replace(from=n, text=\"text\", pattern=\"a+\", replacement=\"b\", output=\"out\");\n\
         emit r subject \"file\" key(\"span\");",
    );
    let mut ok_state = typing_state(&ok);
    let Expression::Select(select) = &ok.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = crate::factory::select(&instrumentation::Off)
        .type_select(&ok_state, &ok.linked.steps[0].name, select)
        .expect("select");
    ok_state.steps.push(first);
    let Expression::Call(ok_call) = &ok.linked.steps[1].expression else {
        panic!("expected replace");
    };
    let _typed = owner
        .type_replace(&ok_state, &ok.linked.steps[1].name, ok_call)
        .expect("valid replace");

    let bad = check_query(
        "let n = select id, text, file, span from \"syntax-tree\";\n\
         let r = replace(from=n, text=\"text\", pattern=\"[unclosed\", replacement=\"b\", output=\"out\");\n\
         emit r subject \"file\" key(\"span\");",
    );
    let mut bad_state = typing_state(&bad);
    let Expression::Select(bad_select) = &bad.linked.steps[0].expression else {
        panic!("expected select");
    };
    let bad_first = crate::factory::select(&instrumentation::Off)
        .type_select(&bad_state, &bad.linked.steps[0].name, bad_select)
        .expect("select");
    bad_state.steps.push(bad_first);
    let Expression::Call(bad_call) = &bad.linked.steps[1].expression else {
        panic!("expected replace");
    };
    let err = owner
        .type_replace(&bad_state, &bad.linked.steps[1].name, bad_call)
        .expect_err("invalid regex");
    assert!(matches!(err, crate::TypingError::InvalidRegex { .. }));
    assert_eq!(crate::cases::count_enters(&log.events(), point), 2);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 2);
}
