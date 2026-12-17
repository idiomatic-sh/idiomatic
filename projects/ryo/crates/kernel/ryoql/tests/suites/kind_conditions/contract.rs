//! Exercise conditions on a checked query fixture.
use crate::support::syntax::builder;
use instrumentation::Off;
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::kind_conditions::interface::KindConditionsServicePort as _;
use ryo_ryoql::query_tokens::types::Attribution;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = ryo_ryoql::kind_conditions::factory::new(Off);
    let checker = builder::checker(Off);
    let request = QueryRequest {
        text: RyoQlQuery::try_from(QueryView::from(ROOT)).expect("source"),
        named: vec![],
        hosted: vec![],
        observations: vec![],
    };
    let program = checker.check(request).expect("linked").linked;
    let answer = { service.located(&program, "node".into()) };
    assert!(matches!(answer,Attribution::Located(origin) if usize::from(origin.span.start)==40));
}
