//! Exercise expanding on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_ryoql::check::types::QueryRequest;
use ryo_ryoql::checking::interface::CheckingServicePort as _;
use ryo_ryoql::checking::types::ImportGraph;
use ryo_ryoql::expanding::interface::ExpandingServicePort as _;
use ryo_ryoql::program::types::FragmentPrograms;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::rooting::interface::RootingServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = factory::expansion(Off);
    let mut program = factory::reader(Off).read(ROOT.into()).expect("root");
    let request = QueryRequest {
        text: RyoQlQuery::try_from(QueryView::from(ROOT)).expect("source"),
        named: vec![],
        hosted: vec![],
        observations: vec![],
    };
    ryo_ryoql::rooting::factory::new(factory::operators(Off), Off)
        .assign_root_identities(&mut program);
    let checks = ryo_ryoql::checking::factory::new(Off).fragments_checked(
        &request.text,
        &program,
        &FragmentPrograms::default(),
        ImportGraph::default(),
    );
    let answer = {
        service
            .prepare_root_link(&request.text, &program, checks)
            .expect("valid root")
    };
    assert_eq!(u64::from(answer.next), 1);
}
