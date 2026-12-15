//! Exercise repeated successful and refused operations through the same session owner.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::typing_sessions::interface::{
    StatementTypingServicePort as _, TypingSessionsServicePort,
};

use crate::lower::types::WrittenText;
use crate::typing::errors::TypingError;
use crate::typing::types::{LocatedFault, PreparedTyping, TypedQuery, TypingRefusal};
use ryo_operators::StepCount;
use ryo_table::table::types::ColumnName;

#[test]
fn repeated_checks_borrow_the_recorders_selected_for_each_owner() {
    let first = TestEventLog::default();
    let second = TestEventLog::default();
    let left = super::factory::new(first.clone(), crate::factory::statements);
    let right = super::factory::new(second.clone(), crate::factory::statements);
    check(&left, 0);
    assert_eq!(second.events(), Vec::new());
    check(&right, 0);
    check(&left, 2);
    let output = "ryo_plan::typing::concepts::checks::service::output_headings";
    assert_eq!(count_leaves(&first.events(), output), 4);
    assert_eq!(count_leaves(&second.events(), output), 2);
}

fn check(service: &impl TypingSessionsServicePort<Instruments = TestEventLog>, previous: usize) {
    let output = "ryo_plan::typing::concepts::checks::service::output_headings";
    assert_eq!(
        count_enters(&service.instruments().events(), output),
        previous
    );
    let mut query = crate::cases::check_query(crate::cases::ALPHA_ROOT_QUERY);
    let state = crate::cases::typing_state(&query);
    assert_eq!(
        service.session().run_typing(PreparedTyping {
            query: &query,
            catalog_steps: state.catalog_steps,
            closed_words: state.closed_words,
            hosted: state.steps,
        }),
        Ok(TypedQuery {
            steps: StepCount::from(1_u64),
            headings: ["id", "file", "span"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec()
        })
    );
    query.linked.emit.subject = ColumnName::from("unknown".to_owned());
    let invalid = crate::cases::typing_state(&query);
    assert_eq!(
        service.session().run_typing(PreparedTyping {
            query: &query,
            catalog_steps: invalid.catalog_steps,
            closed_words: invalid.closed_words,
            hosted: invalid.steps,
        }),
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
    assert_eq!(
        count_enters(&service.instruments().events(), output),
        previous + 2
    );
}
