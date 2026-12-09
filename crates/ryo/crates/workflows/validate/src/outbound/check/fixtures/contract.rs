//! What every check adapter must pass.

use super::super::interface::CheckPort;
use ryo_operators::OperatorName;
use ryo_relations::RelationName;
use ryo_ryoql::{Attribution, QueryRequest, QueryView, RyoQlQuery};

/// Runs the shared behavioral contract against any `CheckPort` implementation.
pub(crate) fn check(adapter: &impl CheckPort) {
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
    let Err(_) = refused else {
        panic!("unknown-relation query must be refused");
    };
}
