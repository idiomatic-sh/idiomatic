//! Shared behavioral contract every `query_headings` adapter and fake must pass.

use super::super::interface::QueryHeadingsPort;
use ryo_ryoql::{QueryView, RyoQlQuery};

/// Verifies that any `QueryHeadingsPort` resolves headings deterministically for a valid query.
pub(crate) fn check(adapter: &impl QueryHeadingsPort) {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\";\nemit nodes subject id key(id);",
    ))
    .expect("valid query text parses into RyoQlQuery");

    let first = adapter
        .headings(&query)
        .expect("valid query resolves headings");
    let second = adapter
        .headings(&query)
        .expect("repeated valid query resolves headings");
    assert_eq!(
        first, second,
        "QueryHeadingsPort::headings must answer deterministically for identical queries"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
