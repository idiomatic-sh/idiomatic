//! Shared behavioral contract every `refusal` adapter and fake must pass.

use super::super::interface::RefusalOutboundPort;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Verifies that any `RefusalOutboundPort` deterministically answers a `Refusal` for a query.
pub(crate) fn check(adapter: &impl RefusalOutboundPort) {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select * from \"no-such-relation\";\nemit rows subject id key(id);",
    ))
    .expect("query text parses into RyoQlQuery");

    let first = adapter.refusal(&query, &[]);
    let second = adapter.refusal(&query, &[]);
    assert_eq!(
        first, second,
        "RefusalOutboundPort::refusal must answer deterministically for identical inputs"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
