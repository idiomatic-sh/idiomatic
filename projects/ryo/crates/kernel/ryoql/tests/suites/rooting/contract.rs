//! Exercise rooting on a checked query fixture.
use crate::support::syntax::builder;
use instrumentation::Off;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::rooting::interface::RootingServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = ryo_ryoql::rooting::factory::new(builder::operators(Off), Off);
    let mut program = builder::reader(Off).read(ROOT.into()).expect("root");
    let id = QuerySourceId::from(QueryView::from("sample"));
    let answer = {
        service.attribute_root(&mut program, &id);
        program.origins.len()
    };
    assert_eq!(answer, 2);
}
