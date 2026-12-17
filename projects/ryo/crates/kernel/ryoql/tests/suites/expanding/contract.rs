//! Exercise expanding on a checked query fixture.
use crate::support::syntax::builder;
use instrumentation::Off;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::checking::types::FragmentChecks;
use ryo_ryoql::expanding::interface::ExpandingServicePort as _;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = builder::expansion(Off);
    let mut program = builder::reader(Off).read(ROOT.into()).expect("root");
    let request = QueryRequest {
        text: RyoQlQuery::try_from(QueryView::from(ROOT)).expect("source"),
        named: vec![],
        hosted: vec![],
        observations: vec![],
    };
    let answer = {
        service
            .prepare_root_link(&request.text, &mut program, &FragmentChecks::default())
            .expect("valid root")
    };
    assert_eq!(u64::from(answer.next), 1);
}
