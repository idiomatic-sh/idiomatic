//! Exercise ryo ql syntax on a checked query fixture.
use crate::support::syntax::builder;
use instrumentation::Off;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = builder::reader(Off);
    let answer = { service.read(ROOT.into()).expect("root") };
    assert_eq!(answer.steps.len(), 1);
}
