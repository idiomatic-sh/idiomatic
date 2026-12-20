//! Exercise operation shapes on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_ryoql::operation_shapes::interface::OperationShapesServicePort as _;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = ryo_ryoql::operation_shapes::factory::new(factory::operators(Off), Off);
    let program = factory::reader(Off).read(ROOT.into()).expect("root");
    let answer = { service.operators_used(&program) };
    assert_eq!(answer.0, [OperatorName::Select]);
}
