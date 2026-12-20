//! The five build-139 operation shape and first-use summary cases.
use super::interface::OperationShapesServicePort;
use crate::cases_test as cases;
use crate::check::interface::CheckServicePort as _;
use crate::check::types::CheckedQuery;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators::operator_catalog::types::OperatorLookup;
use ryo_operators::operator_catalog::types::OperatorName;

fn checked_program() -> CheckedQuery {
    cases::checker(Off)
        .check(cases::request(
            "let first=select * from \"function\"; let second=select * from \"function\"; let last=project(from=first,columns=[file]); emit last subject file key(file);",
            &cases::catalog(&[]),
        ))
        .expect("valid original select and project program")
}

#[test]
fn a_program_reads_each_relation_once() {
    let summary = cases::checker(Off).summary(&checked_program());
    assert_eq!(summary.relations.len(), 1);
    assert_eq!(summary.relations[0].as_ref(), "function");
}

#[test]
fn a_program_uses_select_and_project() {
    let kit = Recorder::default();
    let summary = cases::checker(kit.clone()).summary(&checked_program());
    let snapshot = kit.snapshot().expect("balanced summary");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.check.summary"].calls, 1);
    assert_eq!(
        points["ryo_ryoql::operation_shapes::service::operators_used"].calls,
        1
    );
    assert_eq!(
        summary.operators,
        [OperatorName::Select, OperatorName::Project]
    );
}

#[test]
fn project_is_an_operation() {
    let shape = super::constants::shape_for(OperatorName::Project).expect("project is callable");
    assert_eq!(shape.operator, OperatorName::Project);
}

#[test]
fn every_operator_but_select_has_a_shape() {
    let operators = cases::operators(Off);
    for &operator in operators.operators() {
        if operator == OperatorName::Select {
            continue;
        }
        let shape =
            super::constants::shape_for(operator).expect("every published callable has a shape");
        assert_eq!(shape.operator, operator);
    }
}

#[test]
fn sort_is_not_an_operation() {
    let operators = cases::operators(Off);
    assert!(matches!(
        operators.find("sort".into()),
        OperatorLookup::Unknown
    ));
}

fn check(service: &impl OperationShapesServicePort) {
    let mut program = checked_program().linked;
    assert_eq!(
        service.operators_used(&program).0,
        [OperatorName::Select, OperatorName::Project]
    );
    program.steps.clear();
    assert_eq!(
        service.operators_used(&program).0,
        Vec::<OperatorName>::new()
    );
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(cases::operators(Off), Off));
}
