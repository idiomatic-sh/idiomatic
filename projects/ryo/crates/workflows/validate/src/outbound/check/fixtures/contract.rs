//! What every check adapter must pass.

use super::super::interface::CheckOutboundPort;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_relations::description::types::RelationName;
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::query_tokens::types::{Attribution, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

/// Runs the shared behavioral contract against any `CheckOutboundPort` implementation.
pub(crate) fn check(adapter: &impl CheckOutboundPort) {
    let valid_text = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ))
    .expect("valid query text parses into RyoQlQuery");
    let checked = adapter
        .check(QueryRequest {
            text: valid_text,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("valid query passes check");

    let summary = adapter.summary(&checked);
    assert_eq!(
        summary.relations,
        vec![RelationName::from(String::from("syntax-tree"))]
    );
    assert_eq!(summary.operators, vec![OperatorName::Select]);

    assert!(matches!(
        adapter.locate(&checked, QueryView::from("function_item")),
        Attribution::Located(_)
    ));
    assert_eq!(
        adapter.locate(&checked, QueryView::from("missing_kind")),
        Attribution::Unlocated
    );

    let repeated_text = RyoQlQuery::try_from(QueryView::from(
        "let first = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nlet second = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit first subject id key(id);",
    ))
    .expect("repeated-kind query text parses into RyoQlQuery");
    let checked_repeated = adapter
        .check(QueryRequest {
            text: repeated_text,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("repeated-kind query passes check");
    assert_eq!(
        adapter.locate(&checked_repeated, QueryView::from("function_item")),
        Attribution::Unlocated,
        "kind compared more than once must be Unlocated"
    );

    let unknown_text = RyoQlQuery::try_from(QueryView::from(
        "let rows = select * from \"no-such-relation\";\nemit rows subject id key(id);",
    ))
    .expect("unknown-relation query text parses into RyoQlQuery");
    let refused = adapter.check(QueryRequest {
        text: unknown_text,
        hosted: Vec::new(),
        observations: Vec::new(),
        named: Vec::new(),
    });
    let Err(error) = refused else {
        panic!("unknown-relation query must be refused");
    };
    let inner = if let CheckError::Located { error: wrapped, .. } = &error {
        wrapped.as_ref()
    } else {
        &error
    };
    assert!(
        matches!(
            inner,
            CheckError::UnknownRelation { name, .. } if name.as_ref() == "no-such-relation"
        ),
        "unknown-relation query must return CheckError::UnknownRelation, got {error:?}"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
