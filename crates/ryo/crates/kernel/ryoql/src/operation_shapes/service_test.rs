//! The five build-139 operation shape and first-use summary cases.
use super::service::{operators_used, relations_read, shape_named};
use crate::cases::Environment;
use crate::{OperationName, QueryView, Syntax as _, SyntaxService, WrittenProgram};
use instrumentation::Off;
use ryo_operators::{
    OperatorCatalog as _, OperatorName, OperatorWord,
    operator_catalog::service::OperatorCatalogService,
};
use ryo_relations::{Catalog as _, CatalogService, RelationLookup, RelationName};

fn program() -> WrittenProgram {
    SyntaxService::<Environment<Off>>::new(Off).read(
        "let first=select * from \"function\"; let second=select * from \"function\"; let last=project(from=first,columns=[file]); emit last subject file key(file);".into()
    ).expect("valid original select and project program")
}

#[test]
fn a_program_reads_each_relation_once() {
    let operators = OperatorCatalogService::new(Off);
    let resolve_relation = |written: QueryView<'_>| match CatalogService
        .relation_named(<&str>::from(written).into())
    {
        RelationLookup::Found(relation) => Some(RelationName::from(
            <&str>::from(CatalogService.name(relation)).to_owned(),
        )),
        RelationLookup::NotARelation => None,
    };
    let find_operator = |word: OperatorWord<'_>| operators.find(word);
    let actual = relations_read(&resolve_relation, &find_operator, &[], &program());
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].as_ref(), "function");
}
#[test]
fn a_program_uses_select_and_project() {
    let operators = OperatorCatalogService::new(Off);
    assert_eq!(
        operators_used(&|word| operators.find(word), &program()),
        [OperatorName::Select, OperatorName::Project]
    );
}
#[test]
fn project_is_an_operation() {
    let operators = OperatorCatalogService::new(Off);
    let shape = shape_named(
        &|word| operators.find(word),
        &OperationName::from("project".to_owned()),
    )
    .expect("project is callable");
    assert_eq!(shape.operator, OperatorName::Project);
}
#[test]
fn every_operator_but_select_has_a_shape() {
    let operators = OperatorCatalogService::new(Off);
    let find_operator = |word: OperatorWord<'_>| operators.find(word);
    for &operator in operators.operators() {
        if operator == OperatorName::Select {
            continue;
        }
        let name = OperationName::from(<&str>::from(operators.word(operator)).to_owned());
        let shape =
            shape_named(&find_operator, &name).expect("every published callable has a shape");
        assert_eq!(shape.operator, operator);
    }
}
#[test]
fn sort_is_not_an_operation() {
    let operators = OperatorCatalogService::new(Off);
    assert!(
        shape_named(
            &|word| operators.find(word),
            &OperationName::from("sort".to_owned())
        )
        .is_none()
    );
}
