//! The five build-139 operation shape and first-use summary cases.
use super::service::{operators_used, relations_read, shape_named};
use crate::cases::Environment;
use crate::{OperationName, Syntax as _, SyntaxService, WrittenProgram};
use instrumentation::Off;
use ryo_operators::{
    OperatorCatalog as _, OperatorName, operator_catalog::service::OperatorCatalogService,
};
use ryo_relations::CatalogService;

fn program() -> WrittenProgram {
    SyntaxService::<Environment<Off>>::new(Off).read(
        "let first=select * from \"function\"; let second=select * from \"function\"; let last=project(from=first,columns=[file]); emit last subject file key(file);".into()
    ).expect("valid original select and project program")
}

#[test]
fn a_program_reads_each_relation_once() {
    let actual = relations_read(
        &CatalogService,
        &OperatorCatalogService::new(Off),
        &[],
        &program(),
    );
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].as_ref(), "function");
}
#[test]
fn a_program_uses_select_and_project() {
    assert_eq!(
        operators_used(&OperatorCatalogService::new(Off), &program()),
        [OperatorName::Select, OperatorName::Project]
    );
}
#[test]
fn project_is_an_operation() {
    let operators = OperatorCatalogService::new(Off);
    let shape = shape_named(&operators, &OperationName::from("project".to_owned()))
        .expect("project is callable");
    assert_eq!(shape.operator, OperatorName::Project);
}
#[test]
fn every_operator_but_select_has_a_shape() {
    let operators = OperatorCatalogService::new(Off);
    for &operator in operators.operators() {
        if operator == OperatorName::Select {
            continue;
        }
        let name = OperationName::from(<&str>::from(operators.word(operator)).to_owned());
        let shape = shape_named(&operators, &name).expect("every published callable has a shape");
        assert_eq!(shape.operator, operator);
    }
}
#[test]
fn sort_is_not_an_operation() {
    assert!(
        shape_named(
            &OperatorCatalogService::new(Off),
            &OperationName::from("sort".to_owned())
        )
        .is_none()
    );
}
