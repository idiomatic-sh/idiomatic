//! Exercise validation on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_ryoql::check::types::PlanParameter;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_ryoql::validation::interface::ValidationServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service =
        ryo_ryoql::validation::factory::new(factory::relations(Off), factory::operators(Off), Off);
    let program = factory::reader(Off).read(ROOT.into()).expect("root");
    let request = QueryRequest {
        text: RyoQlQuery::try_from(QueryView::from(ROOT)).expect("source"),
        named: vec![],
        hosted: vec![],
        observations: vec![],
    };
    let answer = { service.validate(&program, &request).expect("valid") };
    assert_eq!(answer.0, Vec::<PlanParameter>::new());
}
