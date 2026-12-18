//! Exercise program text on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_ryoql::program_text::interface::ProgramTextServicePort as _;

const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = factory::grammar(Off);
    let answer = { service.read_program(ROOT.into()).expect("root") };
    assert_eq!(answer.emit.step.0.as_ref(), "hits");
}
