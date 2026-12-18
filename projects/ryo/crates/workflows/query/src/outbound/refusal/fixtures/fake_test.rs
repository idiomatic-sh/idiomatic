//! Contract and scripted-spanned proofs for [`RefusalFake`].
use super::super::super::interface::RefusalOutboundPort as _;
use super::super::super::types::{Refusal, RefusalText};
use super::RefusalFake;
use ryo_ryoql::check::types::{RefusedKind, RefusedQuery};
use ryo_ryoql::query_tokens::types::{
    Attribution, ByteOffset, QuerySpan, QueryView, RefusalMessage as RyoqlRefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

#[test]
fn passes_contract_and_returns_spanned_when_configured() {
    let unspanned = RefusalFake::unspanned();
    crate::outbound::refusal::fixtures::contract::check(&unspanned);
    assert_eq!(unspanned.calls(), 2_usize);

    let message = RefusalText::from("unknown relation");
    assert_eq!(message.as_ref(), "unknown relation");
    assert_eq!(message.to_string(), "unknown relation");

    let spanned_query = RefusedQuery {
        kind: RefusedKind::UnknownRelation,
        message: RyoqlRefusalMessage::from(String::from("unknown relation")),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(7_usize),
        },
        origin: Attribution::Unlocated,
    };
    let spanned = RefusalFake::answering(Refusal::Spanned(spanned_query.clone()));
    crate::outbound::refusal::fixtures::contract::check(&spanned);

    let query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select * from \"unknown\";\nemit rows subject id key(id);",
    ))
    .expect("query parses");
    assert_eq!(
        spanned.refusal(&query, &[]),
        Refusal::Spanned(spanned_query)
    );
}
