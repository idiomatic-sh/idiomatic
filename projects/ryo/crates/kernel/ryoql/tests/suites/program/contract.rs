//! Exercise program on a checked query fixture.
use crate::support::syntax::factory;
use instrumentation::Off;
use ryo_ryoql::program::interface::ProgramServicePort as _;
use ryo_ryoql::query_tokens::types::StepIdentified;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
const ROOT: &str =
    r#"let hits=select * from "function" where kind="node"; emit hits subject file key(file);"#;
#[test]
fn public_contract() {
    let service = ryo_ryoql::program::factory::new(Off);
    let mut program = factory::reader(Off).read(ROOT.into()).expect("root");
    program.emit.step.1 = StepIdentified::Unassigned;
    let answer = {
        service.assign_root(
            &mut program.steps,
            &mut program.emit.step,
            &mut program.observations,
        );
        program.emit.step.1
    };
    assert_eq!(answer, StepIdentified::Assigned(0.into()));
}
