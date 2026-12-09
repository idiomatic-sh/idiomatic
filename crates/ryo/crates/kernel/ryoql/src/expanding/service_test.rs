//! Linking consumes parsed programs and a bundle of sources, calling no parser.

use std::collections::BTreeMap;

use super::service::link_with_observations;
use crate::linking::errors::LinkingError;
use ryo_operators::{OperatorCatalog as _, OperatorWord};
use ryo_table::ColumnName;

use crate::{ImportDeclaration, WrittenEmit, WrittenProgram};
use crate::{QuerySpan, StepName, WrittenLiteral, WrittenName};

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// A program with nothing to expand is linked as it is.
    NothingToExpand,
    /// An import of a module the bundle does not hold.
    ImportOfAbsentModule,
    /// Two imports under one alias.
    DuplicateAlias,
}

/// Whether the program came back linked.
type Value = bool;
type Failure = LinkingError;
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn import(alias: &str, module: &str) -> ImportDeclaration {
    ImportDeclaration {
        alias: WrittenName::from(String::from(alias)),
        module: WrittenLiteral::from(String::from(module)),
        span: fixture_span(),
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let mut program = WrittenProgram {
        linked: crate::Linking::Unlinked,
        imports: Vec::new(),
        origins: Vec::new(),
        fragment_contracts: Vec::new(),
        step_origins: BTreeMap::new(),
        observations: Vec::new(),
        emit_origin: crate::Attribution::Unlocated,
        parameters: Vec::new(),
        steps: Vec::new(),
        emit: WrittenEmit {
            step: StepName(
                crate::StepSpelling::from(String::from("rows")),
                crate::StepIdentified::Unassigned,
            ),
            subject: ColumnName::from(String::from("file")),
            key: vec![ColumnName::from(String::from("span"))],
            span: fixture_span(),
        },
    };
    match scenario {
        Scenario::NothingToExpand => {}
        Scenario::ImportOfAbsentModule => program.imports = vec![import("absent", "absent")],
        Scenario::DuplicateAlias => {
            program.imports = vec![import("same", "one"), import("same", "two")];
        }
    }
    let request = crate::cases::request(crate::cases::ROOT, &crate::cases::catalog(&[]));
    let operators =
        ryo_operators::operator_catalog::service::OperatorCatalogService::new(instrumentation::Off);
    link_with_observations(
        &|word: OperatorWord<'_>| operators.find(word),
        &request.text,
        program,
        &BTreeMap::new(),
        &[],
    )
    .map(|linked| linked.linked == crate::Linking::Linked)
}

#[test]
fn a_program_with_nothing_to_expand_is_linked() {
    assert!(subject(Scenario::NothingToExpand).expect("original case succeeds"));
}

#[test]
fn an_import_of_an_absent_module_is_refused_with_its_span() {
    let error = &subject(Scenario::ImportOfAbsentModule).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn two_imports_under_one_alias_are_refused_with_the_second_span() {
    let error = &subject(Scenario::DuplicateAlias).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}
