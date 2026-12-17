//! Unit tests for grouping, ordering, semantic rendering, and span projection typing.
use super::interface::GroupingServicePort;
use crate::cases;
use crate::cases::TestEventLog;
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::typing::concepts::select::interface::SelectServicePort as _;
use crate::typing::service_test;
use crate::typing::service_test::missing_input;
use crate::typing::types::OpName;
use instrumentation::Off;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::CellKind::File;
use ryo_table::table::types::CellKind::Node;
use ryo_table::table::types::CellKind::Number;
use ryo_table::table::types::CellKind::Span;
use ryo_table::table::types::CellKind::Symbol;

#[test]
fn typing_operators_validates_group_count_and_span_bounds() {
    let log = TestEventLog::default();
    let owner = super::factory::new(
        setup::checks(log.clone()),
        setup::resolve(log.clone()),
        log.clone(),
    );
    let point = "ryo_plan::typing::concepts::grouping::service::type_span_bounds";
    let checked = cases::check_query(
        "let n = select id, file, span from \"syntax-tree\";\n\
         let b = span-bounds(from=n, span=\"span\", start-output=\"s\", end-output=\"e\");\n\
         let g = group-count(from=b, keys=[\"file\"], count=\"cnt\");\n\
         emit g subject \"file\" key(\"file\");",
    );
    let mut state = lower_fixture::typing_state(&checked);
    let Expression::Select(select) = &checked.linked.steps[0].expression else {
        panic!("expected select");
    };
    let first = setup::select(Off.clone())
        .type_select(&state, &checked.linked.steps[0].name, select)
        .expect("select");
    state.steps.push(first);
    let Expression::Call(bounds_call) = &checked.linked.steps[1].expression else {
        panic!("expected span-bounds");
    };
    let second = owner
        .type_span_bounds(&state, &checked.linked.steps[1].name, bounds_call)
        .expect("span-bounds");
    assert_eq!(
        second.fields[3..]
            .iter()
            .map(|field| (field.name.as_ref(), field.kind))
            .collect::<Vec<_>>(),
        [("s", Number), ("e", Number)]
    );
    state.steps.push(second);
    let Expression::Call(group_call) = &checked.linked.steps[2].expression else {
        panic!("expected group-count");
    };
    let third = owner
        .type_group_or_order(
            &state,
            &checked.linked.steps[2].name,
            OpName("group-count"),
            group_call,
        )
        .expect("group-count");
    let names: Vec<&str> = third.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["file", "cnt"]);
    assert_eq!(cases::count_enters(&log.events(), point), 1);
    assert_eq!(cases::count_leaves(&log.events(), point), 1);
}

#[test]
fn grouping_contract() {
    check(&super::factory::new(
        setup::checks(Off),
        setup::resolve(Off),
        Off,
    ));
}

fn check(service: &impl GroupingServicePort) {
    let count_query =
        service_test::operator_query(r#"group-count(from=n, keys=["file"], count="cnt")"#);
    let (count_state, count_name, count_call) =
        service_test::operator_input(&count_query, &[("file", File), ("id", Node)]);
    let count_expected = service_test::local_step(count_name, &[("file", File), ("cnt", Number)]);
    let count_unbound = lower_fixture::typing_state(&count_query);
    assert_eq!(
        service.type_group_or_order(&count_state, count_name, OpName("group-count"), count_call),
        Ok(count_expected)
    );
    assert_eq!(
        service.type_group_or_order(
            &count_unbound,
            count_name,
            OpName("group-count"),
            count_call
        ),
        Err(missing_input(&count_unbound))
    );

    let bounds_query = service_test::operator_query(
        r#"span-bounds(from=n, span="span", start-output="lo", end-output="hi")"#,
    );
    let (bounds_state, bounds_name, bounds_call) =
        service_test::operator_input(&bounds_query, &[("file", File), ("span", Span)]);
    let bounds_expected = service_test::local_step(
        bounds_name,
        &[
            ("file", File),
            ("span", Span),
            ("lo", Number),
            ("hi", Number),
        ],
    );
    let bounds_unbound = lower_fixture::typing_state(&bounds_query);
    assert_eq!(
        service.type_span_bounds(&bounds_state, bounds_name, bounds_call),
        Ok(bounds_expected)
    );
    assert_eq!(
        service.type_span_bounds(&bounds_unbound, bounds_name, bounds_call),
        Err(missing_input(&bounds_unbound))
    );

    let render_query = service_test::operator_query(
        r#"render-syntax(from=n, node="id", context="assignment-target", output="rendered")"#,
    );
    let (render_state, render_name, render_call) =
        service_test::operator_input(&render_query, &[("id", Node), ("file", File)]);
    let render_expected = service_test::local_step(
        render_name,
        &[("id", Node), ("file", File), ("rendered", Symbol)],
    );
    let render_unbound = lower_fixture::typing_state(&render_query);
    assert_eq!(
        service.type_render_syntax(&render_state, render_name, render_call),
        Ok(render_expected)
    );
    assert_eq!(
        service.type_render_syntax(&render_unbound, render_name, render_call),
        Err(missing_input(&render_unbound))
    );

    let fit_query = service_test::operator_query(
        r#"fits-rendered(from=n, texts=["text"], literals=["(",")"], span="span", max-line=80, tab-width=4)"#,
    );
    let (fit_state, fit_name, fit_call) =
        service_test::operator_input(&fit_query, &[("text", Symbol), ("span", Span)]);
    let fit_expected = service_test::local_step(fit_name, &[("text", Symbol), ("span", Span)]);
    let fit_unbound = lower_fixture::typing_state(&fit_query);
    assert_eq!(
        service.type_fits_rendered(&fit_state, fit_name, fit_call),
        Ok(fit_expected)
    );
    assert_eq!(
        service.type_fits_rendered(&fit_unbound, fit_name, fit_call),
        Err(missing_input(&fit_unbound))
    );

    let span_query = service_test::operator_query(
        r#"span-between(from=n, start="span", end="span", output="range")"#,
    );
    let (span_state, span_name, span_call) =
        service_test::operator_input(&span_query, &[("file", File), ("span", Span)]);
    let span_expected = service_test::local_step(
        span_name,
        &[("file", File), ("span", Span), ("range", Span)],
    );
    let span_unbound = lower_fixture::typing_state(&span_query);
    assert_eq!(
        service.type_span_between(&span_state, span_name, span_call),
        Ok(span_expected)
    );
    assert_eq!(
        service.type_span_between(&span_unbound, span_name, span_call),
        Err(missing_input(&span_unbound))
    );
}
