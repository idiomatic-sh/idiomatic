//! Unit tests for regex-backed `source-matches` and `replace` typing.
use super::interface::PatternTypingServicePort;
use crate::cases;
use crate::cases::TestEventLog;
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::typing::concepts::select::interface::SelectServicePort as _;
use crate::typing::service_test;
use crate::typing::service_test::missing_input;
use instrumentation::Off;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::CellKind::File;
use ryo_table::table::types::CellKind::Span;
use ryo_table::table::types::CellKind::Symbol;

#[test]
fn type_replace_accepts_valid_regex_and_refuses_invalid_regex() {
    let log = TestEventLog::default();
    let owner = super::factory::new(
        setup::checks(log.clone()),
        setup::resolve(log.clone()),
        log.clone(),
    );
    let point = "ryo_plan::typing::concepts::pattern_typing::service::type_replace";
    let ok = cases::check_query(
        "let n = select id, text, file, span from \"syntax-tree\";\n\
         let r = replace(from=n, text=\"text\", pattern=\"a+\", replacement=\"b\", output=\"out\");\n\
         emit r subject \"file\" key(\"span\");",
    );
    let mut ok_state = lower_fixture::typing_state(&ok);
    let Expression::Select(select) = &ok.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = setup::select(Off.clone())
        .type_select(&ok_state, &ok.linked.steps[0].name, select)
        .expect("select");
    ok_state.steps.push(first);
    let Expression::Call(ok_call) = &ok.linked.steps[1].expression else {
        panic!("expected replace");
    };
    let _typed = owner
        .type_replace(&ok_state, &ok.linked.steps[1].name, ok_call)
        .expect("valid replace");

    let bad = cases::check_query(
        "let n = select id, text, file, span from \"syntax-tree\";\n\
         let r = replace(from=n, text=\"text\", pattern=\"[unclosed\", replacement=\"b\", output=\"out\");\n\
         emit r subject \"file\" key(\"span\");",
    );
    let mut bad_state = lower_fixture::typing_state(&bad);
    let Expression::Select(bad_select) = &bad.linked.steps[0].expression else {
        panic!("expected select");
    };
    let bad_first = setup::select(Off.clone())
        .type_select(&bad_state, &bad.linked.steps[0].name, bad_select)
        .expect("select");
    bad_state.steps.push(bad_first);
    let Expression::Call(bad_call) = &bad.linked.steps[1].expression else {
        panic!("expected replace");
    };
    let err = owner
        .type_replace(&bad_state, &bad.linked.steps[1].name, bad_call)
        .expect_err("invalid regex");
    assert!(matches!(
        err,
        crate::typing::errors::TypingError::InvalidRegex { .. }
    ));
    assert_eq!(cases::count_enters(&log.events(), point), 2);
    assert_eq!(cases::count_leaves(&log.events(), point), 2);
}

#[test]
fn patterns_contract() {
    check(&super::factory::new(
        setup::checks(Off),
        setup::resolve(Off),
        Off,
    ));
}

fn check(service: &impl PatternTypingServicePort) {
    let replace_query = service_test::operator_query(
        r#"replace(from=n, text="text", pattern="a", replacement="b", output="out")"#,
    );
    let (replace_state, replace_name, replace_call) =
        service_test::operator_input(&replace_query, &[("file", File), ("text", Symbol)]);
    let replace_expected = service_test::local_step(
        replace_name,
        &[("file", File), ("text", Symbol), ("out", Symbol)],
    );
    let replace_unbound = lower_fixture::typing_state(&replace_query);
    assert_eq!(
        service.type_replace(&replace_state, replace_name, replace_call),
        Ok(replace_expected)
    );
    assert_eq!(
        service.type_replace(&replace_unbound, replace_name, replace_call),
        Err(missing_input(&replace_unbound))
    );

    let matches_query = service_test::operator_query(
        r#"source-matches(from=n, span="span", pattern="todo", output="hit")"#,
    );
    let (matches_state, matches_name, matches_call) =
        service_test::operator_input(&matches_query, &[("file", File), ("span", Span)]);
    let matches_expected = service_test::local_step(
        matches_name,
        &[("file", File), ("span", Span), ("hit", Span)],
    );
    let matches_unbound = lower_fixture::typing_state(&matches_query);
    assert_eq!(
        service.type_source_matches(&matches_state, matches_name, matches_call),
        Ok(matches_expected)
    );
    assert_eq!(
        service.type_source_matches(&matches_unbound, matches_name, matches_call),
        Err(missing_input(&matches_unbound))
    );
}
