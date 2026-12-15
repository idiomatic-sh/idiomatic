//! Prove the public statement checker contract with accepted and refused output schemas.
use crate::cases;
use crate::lower::types::WrittenText;
use crate::typing::errors::TypingError;
use crate::typing::types::{LocatedFault, PreparedTyping, TypedQuery, TypingRefusal};
use crate::typing_sessions::interface::StatementTypingServicePort;
use instrumentation::Off;
use ryo_operators::StepCount;
use ryo_table::table::types::ColumnName;

#[test]
fn statement_typing_contract() {
    check(&super::factory::new(
        &Off,
        crate::factory::select(&Off),
        crate::factory::calls(&Off),
        crate::typing::concepts::checks::factory::new(&Off),
    ));
}

fn check(service: &impl StatementTypingServicePort) {
    let query = cases::check_query(cases::ALPHA_ROOT_QUERY);
    let state = crate::lower_fixture::typing_state(&query);
    let prepared = PreparedTyping {
        query: &query,
        catalog_steps: state.catalog_steps,
        closed_words: state.closed_words,
        hosted: state.steps,
    };
    assert_eq!(
        service.run_typing(prepared),
        Ok(TypedQuery {
            steps: StepCount::from(1_u64),
            headings: ["id", "file", "span"]
                .map(|name| ColumnName::from(name.to_owned()))
                .to_vec()
        })
    );
    let mut invalid = query.clone();
    invalid.linked.emit.subject = ColumnName::from("absent".to_owned());
    let invalid_state = crate::lower_fixture::typing_state(&invalid);
    let invalid_prepared = PreparedTyping {
        query: &invalid,
        catalog_steps: invalid_state.catalog_steps,
        closed_words: invalid_state.closed_words,
        hosted: invalid_state.steps,
    };
    assert_eq!(
        service.run_typing(invalid_prepared),
        Err(TypingRefusal {
            steps: StepCount::from(1_u64),
            fault: Box::new(LocatedFault {
                origin: invalid.linked.emit_origin.clone(),
                error: TypingError::UnknownColumn {
                    name: WrittenText::from("absent".to_owned()),
                    span: invalid.linked.emit.span
                }
            })
        })
    );
}
