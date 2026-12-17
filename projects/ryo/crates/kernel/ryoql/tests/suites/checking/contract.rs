//! Exercise checking on a checked query fixture.
use crate::support::syntax::builder;
use instrumentation::Off;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::checking::interface::CheckingServicePort as _;
use ryo_ryoql::checking::types::FragmentChecks;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = ryo_ryoql::checking::factory::new(Off);
    let request = QueryRequest {
        text: RyoQlQuery::try_from(QueryView::from(ROOT)).expect("source"),
        named: vec![],
        hosted: vec![],
        observations: vec![],
    };
    let program = builder::reader(Off).read(ROOT.into()).expect("root");
    let answer = {
        service
            .validate_root(&request.text, &program, &FragmentChecks::default())
            .expect("valid")
    };
    assert!(answer.0.is_empty());
}
