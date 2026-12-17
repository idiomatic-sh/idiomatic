//! Exercise repeated successful and refused operations through the same session owner.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::statement_typing::interface::StatementTypingServicePort as _;
use crate::typing_sessions::interface::TypingSessionsServicePort;

use crate::lower::errors::WrittenText;
use crate::typing::errors::TypingError;
use crate::typing::types::{LocatedFault, PreparedTyping, TypedQuery, TypingRefusal};
use ryo_operators::run::types::StepCount;
use ryo_table::table::types::ColumnName;

#[test]
fn repeated_checks_borrow_the_recorders_selected_for_each_owner() {
    let first = TestEventLog::default();
    let second = TestEventLog::default();
    let left_log = first.clone();
    let left = super::factory::new(first.clone(), move || {
        setup::statement_typing(left_log.clone())
    });
    assert_ne!(first, second);
    check(&left, &first, 0);
    assert_eq!(second.events(), Vec::new());
    check(
        &super::factory::new(second.clone(), || setup::statement_typing(second.clone())),
        &second,
        0,
    );
    check(&left, &first, 2);
    let output = "ryo_plan::typing::concepts::checks::service::output_headings";
    assert_eq!(count_leaves(&first.events(), output), 4);
    assert_eq!(count_leaves(&second.events(), output), 2);
}

fn check(
    service: &impl TypingSessionsServicePort<Instruments = TestEventLog>,
    expected: &TestEventLog,
    previous: usize,
) {
    let run = "ryo_plan::typing::concepts::statement_typing::service::run_typing";
    assert_eq!(service.instruments(), expected);
    assert_eq!(count_enters(&expected.events(), run), previous);
    assert_eq!(count_leaves(&expected.events(), run), previous);
    let output = "ryo_plan::typing::concepts::checks::service::output_headings";
    assert_eq!(
        count_enters(&service.instruments().events(), output),
        previous
    );
    let mut query = crate::cases::check_query(crate::cases::ALPHA_ROOT_QUERY);
    let state = crate::cases_test::lower_fixture::typing_state(&query);
    let accepted = PreparedTyping {
        query: &query,
        catalog_steps: state.catalog_steps,
        closed_words: state.closed_words,
        hosted: state.steps,
    };
    assert_eq!(
        service.session().run_typing(accepted),
        Ok(TypedQuery {
            steps: StepCount::from(1_u64),
            headings: ["id", "file", "span"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec()
        })
    );
    let after_valid = expected.events();
    assert_eq!(count_enters(&after_valid, run), previous + 1);
    assert_eq!(count_leaves(&after_valid, run), previous + 1);
    query.linked.emit.subject = ColumnName::from("unknown".to_owned());
    let invalid = crate::cases_test::lower_fixture::typing_state(&query);
    let rejected = PreparedTyping {
        query: &query,
        catalog_steps: invalid.catalog_steps,
        closed_words: invalid.closed_words,
        hosted: invalid.steps,
    };
    assert_eq!(
        service.session().run_typing(rejected),
        Err(TypingRefusal {
            steps: StepCount::from(1_u64),
            fault: Box::new(LocatedFault {
                origin: query.linked.emit_origin.clone(),
                error: TypingError::UnknownColumn {
                    name: WrittenText::from("unknown".to_owned()),
                    span: query.linked.emit.span
                }
            })
        })
    );
    let after_invalid = expected.events();
    assert_eq!(count_enters(&after_invalid, run), previous + 2);
    assert_eq!(count_leaves(&after_invalid, run), previous + 2);
    assert_eq!(
        count_enters(&service.instruments().events(), output),
        previous + 2
    );
}
