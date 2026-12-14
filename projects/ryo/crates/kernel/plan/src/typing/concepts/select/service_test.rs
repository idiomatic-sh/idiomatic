//! Unit tests for `select`, `join`, and fragment relation contract typing.

use super::interface::SelectServicePort as _;
use crate::cases::{ALPHA_ROOT_QUERY, check_query, typing_state};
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
            assert!(state.steps.is_empty());
            Err(TypingError::UnknownStep {
                name: crate::WrittenText::from(String::from("hidden")),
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
