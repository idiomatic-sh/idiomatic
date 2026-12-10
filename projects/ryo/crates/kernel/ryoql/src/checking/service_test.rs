//! Modules are checked for repeated step names and import aliases before any call is expanded.

use super::service::{imports_for, validate_step_names};
use crate::linking::errors::LinkingError;
use crate::{Columns, Expression, Joining, QuerySource, Select, SourceReference};
use crate::{ImportDeclaration, LetStep};
use crate::{
    QuerySourceId, QuerySpan, StepIdentified, StepName, WrittenLiteral, WrittenName,
    WrittenRelation,
};

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// Two steps with different names.
    DistinctSteps,
    /// Two steps with one name.
    RepeatedStep,
    /// Two imports under one alias.
    RepeatedAlias,
}

type Value = ();
type Failure = LinkingError;
/// What a row asks of the service.
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn step(name: &str) -> LetStep {
    LetStep {
        name: StepName(
            crate::StepSpelling::from(String::from(name)),
            StepIdentified::Unassigned,
        ),
        expression: Expression::Select(Select {
            columns: Columns::Every,
            from: QuerySource {
                reference: SourceReference::Relation(WrittenRelation::from(String::from(
                    "function",
                ))),
                alias: ryo_operators::SourceAlias::Unwritten,
                span: fixture_span(),
            },
            join: Joining::Alone,
            filters: Vec::new(),
        }),
        span: fixture_span(),
    }
}

fn import(module: &str) -> ImportDeclaration {
    ImportDeclaration {
        alias: WrittenName::from(String::from("same")),
        module: WrittenLiteral::from(String::from(module)),
        span: fixture_span(),
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let root = QuerySourceId::from(crate::QueryView::from("root"));
    match scenario {
        Scenario::DistinctSteps => validate_step_names(&root, &[step("one"), step("two")]),
        Scenario::RepeatedStep => validate_step_names(&root, &[step("one"), step("one")]),
        Scenario::RepeatedAlias => imports_for(&root, &[import("one"), import("two")]).map(|_| ()),
    }
}

#[test]
fn steps_with_different_names_are_admitted() {
    assert_eq!(
        subject(Scenario::DistinctSteps).expect("original case succeeds"),
        ()
    );
}

#[test]
fn a_step_name_written_twice_is_refused_at_the_second_step() {
    let error = &subject(Scenario::RepeatedStep).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn an_alias_written_twice_is_refused_at_the_second_import() {
    let error = &subject(Scenario::RepeatedAlias).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}
