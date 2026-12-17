//! Exercise ryo ql syntax on a checked query fixture.
use crate::support::syntax::builder;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = builder::reader();
    let answer = { service.read(ROOT.into()).expect("root") };
    assert_eq!(answer.steps.len(), 1);
}
