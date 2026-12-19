//! Proves what the user does next about each error a command can end with.

use super::{Next, RemedyService, RemedyServicePort as _, RemedyText};
use crate::resources::query::run::schemas::RunSchemaError as RunQueryRefusal;
use crate::resources::query::validate::schemas::ValidateSchemaError as ValidateQueryRefusal;
use ryo_language::author::errors::FixedNamesError;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::types::FailedPort;
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{Attribution, ByteOffset, QuerySpan, RefusalMessage};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;

/// What to change is printed as the instruction it is.
#[test]
fn next_fix_succeeds_as_the_instruction() {
    assert_eq!(
        Next::Fix(RemedyText::from("pass the query with `--text`")).to_string(),
        "pass the query with `--text`",
        "Fix prints its instruction verbatim"
    );
}

/// A bug is printed with where to report it.
#[test]
fn next_report_succeeds_with_where_to_report() {
    let said = Next::Report.to_string();
    assert!(said.contains("this is a bug"), "mentions bug: {said}");
    assert!(
        said.contains("/issues/new"),
        "mentions issue tracker URL: {said}"
    );
}

/// A blank query text is fixed by passing the query with `--text`, whichever command refused it.
#[test]
fn a_blank_query_refuses_with_the_text_flag() {
    let fix = Next::Fix(RemedyText::from("pass the query with `--text`"));
    assert_eq!(
        RunQueryRefusal::BlankText.next_action(),
        fix,
        "query run blank text points to --text"
    );
    assert_eq!(
        ValidateQueryRefusal::BlankText.next_action(),
        fix,
        "query validate blank text points to --text"
    );
    assert_eq!(
        RemedyService { next: fix.clone() }.next(),
        fix,
        "RemedyService returns its bound remedy"
    );
}

/// Only a refused kind is told to correct the kind: a query that cannot be compiled is told to correct the text.
#[test]
fn only_a_kind_refusal_is_told_to_correct_the_kind() {
    let empty_span = QuerySpan {
        start: ByteOffset::from(0_usize),
        end: ByteOffset::from(0_usize),
    };
    assert_eq!(
        Next::from(&ValidateError::UnknownKind {
            reason: RefusalMessage::from("no such kind".to_owned()),
            origin: Attribution::Unlocated,
            span: empty_span,
        }),
        Next::Fix(RemedyText::from(
            "correct the kind the query text compares with"
        )),
        "UnknownKind directs the user to fix the compared kind"
    );
    assert_eq!(
        Next::from(&ValidateError::Uncompilable {
            error: RefusedQuery {
                kind: RefusedKind::Invalid,
                message: RefusalMessage::from("cannot compile".to_owned()),
                span: empty_span,
                origin: Attribution::Unlocated,
            },
        }),
        Next::Fix(RemedyText::from(
            "correct the query text where the message says"
        )),
        "Uncompilable directs the user to fix the query text"
    );
}

/// A query the run refuses is fixed in the query text, whichever of the queries it is.
#[test]
fn a_refused_query_is_fixed_in_the_query_text() {
    let refused = RunQueryRefusal::Failed(QueryError::Query {
        reason: "rule `2`: kind `x` names no kind of fake".to_owned(),
    });
    assert_eq!(
        refused.to_string(),
        "rule `2`: kind `x` names no kind of fake",
        "RunSchemaError::Failed forwards QueryError Display"
    );
    assert!(
        matches!(refused.next_action(), Next::Fix(fix) if fix.as_str().contains("query validate")),
        "refused query remedy mentions query validate"
    );
    let unrunnable = QueryError::Unrunnable {
        id: RuleId::try_from(WrittenText::from("1".to_owned())).expect("valid rule id"),
        reason: "kind `bogus_kind` names no kind of rust".to_owned(),
    };
    assert!(
        matches!(Next::from(&unrunnable), Next::Fix(fix) if fix.as_str().contains("query validate")),
        "unrunnable kind error directs the user to fix the query text"
    );
    assert_eq!(
        Next::from(&QueryError::Io {
            what: FailedPort::Cache,
            reason: "corrupt cache".to_owned(),
        }),
        Next::Report,
        "cache I/O failure is reported as a bug"
    );
    assert_eq!(
        Next::from(&FixedNamesError::Empty {
            place: 1_u32.into(),
        }),
        Next::Report,
        "empty fixed name is reported as a bug"
    );
    assert_eq!(
        Next::from(&FixedNamesError::Twice {
            first: 1_u32.into(),
            again: 2_u32.into(),
        }),
        Next::Report,
        "duplicate fixed name is reported as a bug"
    );
}
