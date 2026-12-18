//! Contract and error-variant proofs for [`QueryHeadingsFake`].
use super::super::super::errors::QueryHeadingsError;
use super::super::super::interface::QueryHeadingsOutboundPort as _;
use super::super::super::types::{Heading, Message};
use super::QueryHeadingsFake;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

#[test]
fn passes_contract_and_matches_all_heading_error_variants() {
    let empty = QueryHeadingsFake::empty();
    crate::outbound::query_headings::fixtures::contract::check(&empty);
    assert_eq!(empty.calls(), 2_usize);

    let with_cols = QueryHeadingsFake::answering(Ok(vec![
        Heading::from("id"),
        Heading::from(String::from("kind")),
    ]));
    crate::outbound::query_headings::fixtures::contract::check(&with_cols);

    let query = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id from \"syntax-tree\";\nemit nodes subject id key(id);",
    ))
    .expect("valid query parses");

    let resolved = with_cols.headings(&query).expect("headings resolve");
    assert_eq!(resolved[0].as_ref(), "id");
    assert_eq!(resolved[1].to_string(), "kind");

    let blank_fake = QueryHeadingsFake::answering(Err(QueryHeadingsError::BlankQuery));
    let blank_err = blank_fake
        .headings(&query)
        .expect_err("blank error returned");
    assert!(matches!(blank_err, QueryHeadingsError::BlankQuery));

    let msg = Message::from("unknown relation");
    assert_eq!(msg.as_ref(), "unknown relation");
    assert_eq!(msg.to_string(), "unknown relation");

    let refused_fake = QueryHeadingsFake::answering(Err(QueryHeadingsError::Refused {
        reason: msg.clone(),
    }));
    let refused_err = refused_fake
        .headings(&query)
        .expect_err("refused error returned");
    assert!(
        matches!(&refused_err, QueryHeadingsError::Refused { reason } if reason == &msg),
        "expected QueryHeadingsError::Refused, got {refused_err:?}"
    );
}
