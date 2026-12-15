//! Modules are checked for repeated step names and import aliases before any call is expanded.
use super::service;
use crate::cases::IMPORT;
use crate::linking::errors::LinkingError;
use crate::{
    Check as _, CheckError, Columns, Expression, ImportDeclaration, Joining, LetStep, QuerySource,
    QuerySourceId, QuerySpan, QueryView, Select, SourceReference, StepIdentified, StepName,
    StepSpelling, WrittenLiteral, WrittenName, WrittenRelation, cases,
};
use instrumentation::recording::Recorder;
use ryo_operators::SourceAlias;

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
    cases::span(3, 11)
}

fn step(name: &str) -> LetStep {
    LetStep {
        name: StepName(
            StepSpelling::from(String::from(name)),
            StepIdentified::Unassigned,
        ),
        expression: Expression::Select(Select {
            columns: Columns::Every,
            from: QuerySource {
                reference: SourceReference::Relation(WrittenRelation::from(String::from(
                    "function",
                ))),
                alias: SourceAlias::Unwritten,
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
    let root = QuerySourceId::from(QueryView::from("root"));
    match scenario {
        Scenario::DistinctSteps => service::validate_step_names(&root, &[step("one"), step("two")]),
        Scenario::RepeatedStep => service::validate_step_names(&root, &[step("one"), step("one")]),
        Scenario::RepeatedAlias => {
            service::imports_for(&root, &[import("one"), import("two")]).map(|_| ())
        }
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

#[test]
fn fragment_checks_skip_empty_catalogs_and_identify_the_duplicate_declaration() {
    let kit = Recorder::default();
    let check = cases::checker(kit.clone());
    let _plain = check
        .check(cases::request(cases::ROOT, &cases::catalog(&[])))
        .expect("empty catalog");
    let invalid = "output relation<file:file, file:file>; let hits=select file from \"function\"; return hits;";
    let result = check.check(cases::request(
        IMPORT,
        &cases::catalog(&[("fragment", invalid)]),
    ));
    let Err(CheckError::Located { origin, error }) = result else {
        panic!("expected duplicate column refusal")
    };
    assert_eq!(origin.source_id.to_string(), "fragment");
    assert!(matches!(*error, CheckError::Invalid { .. }));
    let snapshot = kit.snapshot().expect("balanced fragment rejection");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::checking::service::fragments_checked"].calls,
        1
    );
}
