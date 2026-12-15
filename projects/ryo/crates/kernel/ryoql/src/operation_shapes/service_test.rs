//! The five build-139 operation shape and first-use summary cases.
use super::service;
use crate::{Check as _, CheckedQuery, cases};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::operator_catalog::service::OperatorCatalogService;
use ryo_operators::{OperatorCatalog as _, OperatorItems, OperatorLookup, OperatorName};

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
    let shape = service::shape_for(OperatorName::Project).expect("project is callable");
    assert_eq!(shape.operator, OperatorName::Project);
}

#[test]
fn every_operator_but_select_has_a_shape() {
    let operators = OperatorCatalogService::new(OperatorItems::all(), Off);
    for &operator in operators.operators() {
        if operator == OperatorName::Select {
            continue;
        }
        let shape = service::shape_for(operator).expect("every published callable has a shape");
        assert_eq!(shape.operator, operator);
    }
}

#[test]
fn sort_is_not_an_operation() {
    let operators = OperatorCatalogService::new(OperatorItems::all(), Off);
    assert!(matches!(
        operators.find("sort".into()),
        OperatorLookup::Unknown
    ));
}
