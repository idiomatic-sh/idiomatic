//! Unit tests for `select`, `join`, and fragment relation contract typing.

use super::interface::SelectServicePort;
use crate::cases::{ALPHA_ROOT_QUERY, check_query};
use crate::lower::service_test::lower_fixture::typing_state;
use ryo_ryoql::Expression;

#[test]
fn type_select_produces_projected_columns_in_order() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = typing_state(&checked);
    let let_step = &checked.linked.steps[0];
    let Expression::Select(select) = &let_step.expression else {
        panic!("expected select expression");
    };
    let log = crate::cases::TestEventLog::default();
    let owner = crate::factory::select(&log);
    let point = "ryo_plan::typing::concepts::select::service::type_select";
    assert_eq!(crate::cases::count_enters(&log.events(), point), 0);
    let typed = owner
        .type_select(&state, &let_step.name, select)
        .expect("typed select");
    assert_eq!(crate::cases::count_enters(&log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 1);
    let names: Vec<&str> = typed.fields.iter().map(|col| col.name.as_ref()).collect();
    assert_eq!(names, vec!["id", "file", "span"]);
}

#[test]
fn select_propagates_a_replacement_resolvers_refusal_before_checking_filters() {
    use crate::typing::concepts::{conditions, resolve};
    use crate::typing::errors::TypingError;
    use crate::typing::types::{TypedStep, TypingState};
    use ryo_ryoql::QuerySource;

    struct RefusingResolver;

    impl resolve::interface::ResolveServicePort for RefusingResolver {
        fn resolve_source(
            &self,
            state: &TypingState<'_>,
            source: &QuerySource,
        ) -> Result<TypedStep, TypingError> {
            assert_eq!(state.steps, Vec::<TypedStep>::new());
            Err(TypingError::UnknownStep {
                name: crate::lower::types::WrittenText::from(String::from("hidden")),
                span: source.span,
            })
        }
    }

    let checked = check_query(ALPHA_ROOT_QUERY);
    let state = typing_state(&checked);
    let step = &checked.linked.steps[0];
    let Expression::Select(select) = &step.expression else {
        panic!("expected select expression");
    };
    let log = crate::cases::TestEventLog::default();
    let owner = super::factory::new(&log, RefusingResolver, conditions::factory::new(&log));
    let refusal = owner
        .type_select(&state, &step.name, select)
        .expect_err("hidden source");
    let TypingError::UnknownStep { name, span } = refusal else {
        panic!("expected the resolver's unknown step");
    };
    assert_eq!(String::from(name), "hidden");
    assert_eq!(span, select.from.span);
    let point = "ryo_plan::typing::concepts::select::service::type_select";
    assert_eq!(crate::cases::count_enters(&log.events(), point), 1);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 1);
    assert_eq!(
        crate::cases::count_enters(
            &log.events(),
            "ryo_plan::typing::concepts::conditions::service::check_conditions"
        ),
        0
    );
}

#[test]
fn select_contract() {
    use crate::typing::concepts::{conditions, resolve};
    let kit = &instrumentation::Off;
    check(&super::factory::new(
        kit,
        resolve::factory::new(kit),
        conditions::factory::new(kit),
    ));
}

fn check(service: &impl SelectServicePort) {
    use crate::typing::service_test::local_step;
    use ryo_table::table::types::CellKind;
    let frag = "input nodes: relation<id: node, file: file, span: span>;
output relation<id: node, file: file, span: span>;
let kept = select id, file, span from nodes;
return kept;";
    let query = crate::cases::check_query_with(
        r#"import keep from "shared/keep";
let n = select id, file, span from "syntax-tree";
let a = keep(nodes=n);
emit a subject file key(span);"#,
        &[("shared/keep", frag)],
        vec![],
        vec![],
        vec![],
    );
    let contract = &query.linked.fragment_contracts[0];
    let mut state = typing_state(&query);
    state.span = query.linked.steps[1].span;
    let columns = [
        ("id", CellKind::Node),
        ("file", CellKind::File),
        ("span", CellKind::Span),
    ];
    let source = local_step(&query.linked.steps[0].name, &columns);
    let result = &query.linked.steps[1];
    let Expression::Select(select) = &result.expression else {
        panic!("expected select")
    };
    let mut wrong = source.clone();
    wrong.fields[0].kind = CellKind::Number;
    state.steps.push(wrong);
    let mut origin = contract.origin.clone();
    origin.span = contract.inputs[0].span;
    assert_eq!(
        service.check_fragment_inputs(&state, contract),
        Err(crate::typing::errors::TypingError::FragmentContract {
            origin: Box::new(origin),
            message: crate::lower::types::WrittenText::from(
                "expected column `id` of type `node`, found `id` of type `Number`".to_owned()
            )
        })
    );
    state.steps.clear();
    assert_eq!(
        service.type_select(&state, &result.name, select),
        Err(crate::typing::errors::TypingError::UnknownStep {
            name: crate::lower::types::WrittenText::from("n".to_owned()),
            span: query.linked.steps[1].span
        })
    );
    state.steps.push(source);
    assert_eq!(service.check_fragment_inputs(&state, contract), Ok(()));
    let projected = local_step(&result.name, &columns);
    assert_eq!(
        service.type_select(&state, &result.name, select),
        Ok(projected.clone())
    );
    assert_eq!(
        service.check_fragment_output(&state, contract),
        Err(crate::typing::errors::TypingError::FragmentContract {
            origin: Box::new(contract.origin.clone()),
            message: crate::lower::types::WrittenText::from(
                "the returned step was not produced".to_owned()
            )
        })
    );
    state.steps.push(projected);
    assert_eq!(service.check_fragment_output(&state, contract), Ok(()));
}
