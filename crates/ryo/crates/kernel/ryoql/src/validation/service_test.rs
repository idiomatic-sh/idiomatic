//! Validation consumes typed syntax and catalog values without calling a parser or port.

use super::errors::ValidationError;
use super::service::validate_with_observations;
use ryo_operators::{OperatorCatalog as _, OperatorWord};
use ryo_relations::Catalog as _;

use crate::ObservationName;
use crate::{
    Call, Columns, Condition, Expression, Filter, Join, Joining, QuerySource, Select,
    SourceReference, WrittenOperand, WrittenTest,
};
use crate::{LetStep, WrittenEmit, WrittenObservation, WrittenProgram};
use crate::{
    OperationName, QueryOrigin, QuerySourceId, QuerySpan, StepIdentity, StepName, WrittenLiteral,
    WrittenParameter, WrittenRelation,
};
use ryo_table::ColumnName;

#[derive(Clone, Copy)]
enum Scenario {
    IncompatibleNamed,
    Valid,
    UnknownRelation,
    MissingEmitStep,
    DuplicateStep,
    BlankObservation,
    DuplicateObservation,
    UndeclaredParameter,
    UnknownOperation,
    MissingArgument,
    JoinWithoutColumns,
    LocatedStep,
}
type Input = Scenario;
type Value = ();
type Failure = ValidationError;
fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn source(relation: &str) -> LetStep {
    LetStep {
        name: StepName(
            crate::StepSpelling::from(String::from("rows")),
            crate::StepIdentified::Unassigned,
        ),
        expression: Expression::Select(Select {
            columns: Columns::Every,
            from: QuerySource {
                reference: SourceReference::Relation(WrittenRelation::from(String::from(relation))),
                alias: ryo_operators::SourceAlias::Unwritten,
                span: fixture_span(),
            },
            join: Joining::Alone,
            filters: Vec::new(),
        }),
        span: fixture_span(),
    }
}

/// A step that reads the relation `function` and keeps the rows `filter` keeps.
fn filtered(filter: Filter) -> LetStep {
    let mut step = source("function");
    if let Expression::Select(select) = &mut step.expression {
        select.filters = vec![Condition::Test(filter)];
    }
    step
}

/// A step that is the call of the operation `name`, given no arguments.
fn called(name: &str) -> LetStep {
    LetStep {
        name: StepName(
            crate::StepSpelling::from(String::from("rows")),
            crate::StepIdentified::Unassigned,
        ),
        expression: Expression::Call(Call {
            name: OperationName::from(String::from(name)),
            arguments: Vec::new(),
            span: fixture_span(),
        }),
        span: fixture_span(),
    }
}

fn observation(name: &str) -> WrittenObservation {
    WrittenObservation {
        step: StepName(
            crate::StepSpelling::from(String::from("rows")),
            crate::StepIdentified::Unassigned,
        ),
        name: ObservationName::from(String::from(name)),
        span: fixture_span(),
        origin: crate::Attribution::Unlocated,
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let mut program = WrittenProgram {
        linked: crate::Linking::Unlinked,
        imports: Vec::new(),
        origins: Vec::new(),
        fragment_contracts: Vec::new(),
        step_origins: std::collections::BTreeMap::new(),
        observations: Vec::new(),
        emit_origin: crate::Attribution::Unlocated,
        parameters: Vec::new(),
        steps: vec![source("function")],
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
    let mut declarations = Vec::new();
    match scenario {
        Scenario::IncompatibleNamed => {
            for kind in [ryo_table::CellKind::Span, ryo_table::CellKind::File] {
                declarations.push(crate::NamedRelationSchema {
                    name: "function".to_owned().into(),
                    columns: vec![ryo_table::ShapeColumn {
                        name: "column".to_owned().into(),
                        kind,
                    }],
                });
            }
        }
        Scenario::Valid => {}
        Scenario::UnknownRelation => program.steps = vec![source("nothing")],
        Scenario::MissingEmitStep => {
            program.emit.step = StepName(
                crate::StepSpelling::from(String::from("missing")),
                crate::StepIdentified::Unassigned,
            );
        }
        Scenario::UndeclaredParameter => {
            program.steps = vec![filtered(Filter {
                left: WrittenOperand::Parameter(WrittenParameter::from(String::from("limit"))),
                test: WrittenTest::Equal,
                right: WrittenOperand::Text(WrittenLiteral::from(String::from("x"))),
                span: fixture_span(),
            })];
        }
        Scenario::UnknownOperation => program.steps = vec![called("nothing")],
        Scenario::MissingArgument => program.steps = vec![called("span-bounds")],
        Scenario::JoinWithoutColumns => {
            let mut joined = source("function");
            if let Expression::Select(select) = &mut joined.expression {
                select.join = Joining::Joined(Join {
                    source: select.from.clone(),
                    on: Vec::new(),
                });
            }
            program.steps = vec![joined];
        }
        Scenario::LocatedStep => {
            let identity = StepIdentity::from(1);
            let mut unknown = source("nothing");
            unknown.name = StepName(
                crate::StepSpelling::from(String::from("rows")),
                crate::StepIdentified::Assigned(identity),
            );
            program.steps = vec![unknown];
            let _previous = program.step_origins.insert(
                identity,
                QueryOrigin {
                    source_id: QuerySourceId::from(crate::QueryView::from("module")),
                    span: fixture_span(),
                    trace: Vec::new().into(),
                },
            );
        }
        Scenario::DuplicateStep => program.steps.push(source("function")),
        Scenario::BlankObservation => program.observations.push(observation(" \t")),
        Scenario::DuplicateObservation => {
            program.observations = vec![observation("exported"), observation("exported")];
        }
    }
    let operators =
        ryo_operators::operator_catalog::service::OperatorCatalogService::new(instrumentation::Off);
    let lookup_relation = |name: crate::QueryView<'_>| {
        ryo_relations::CatalogService.relation_named(<&str>::from(name).into())
    };
    validate_with_observations(
        &program,
        &lookup_relation,
        &[],
        &declarations,
        fixture_span(),
        &|word: OperatorWord<'_>| operators.find(word),
        &[],
    )
}

#[test]
fn typed_source_and_emit_are_admitted() {
    assert_eq!(
        subject(Scenario::Valid).expect("original case succeeds"),
        ()
    );
}

#[test]
fn unknown_relation_keeps_name_and_span() {
    let error = &subject(Scenario::UnknownRelation).expect_err("original case is refused");
    assert!(
        matches!(error, ValidationError::UnknownRelation { name, span } if name.as_ref() == "nothing" && *span == fixture_span())
    );
}

#[test]
fn missing_emit_step_keeps_name_and_span() {
    let error = &subject(Scenario::MissingEmitStep).expect_err("original case is refused");
    assert!(
        matches!(error, ValidationError::UnknownStep { name, span } if crate::program::service::spelling(name) == "missing" && *span == fixture_span())
    );
}

#[test]
fn duplicate_step_keeps_name_and_span() {
    let error = &subject(Scenario::DuplicateStep).expect_err("original case is refused");
    assert!(
        matches!(error, ValidationError::DuplicateStep { name, span } if crate::program::service::spelling(name) == "rows" && *span == fixture_span())
    );
}

#[test]
fn blank_observation_keeps_span() {
    let error = &subject(Scenario::BlankObservation).expect_err("original case is refused");
    assert!(matches!(error, ValidationError::BlankObservation { span } if *span == fixture_span()));
}

#[test]
fn duplicate_observation_keeps_name_and_span() {
    let error = &subject(Scenario::DuplicateObservation).expect_err("original case is refused");
    assert!(
        matches!(error, ValidationError::DuplicateObservation { name, span } if crate::program::service::spelling(name) == "exported" && *span == fixture_span())
    );
}

#[test]
fn undeclared_parameter_keeps_name_and_span() {
    let error = &subject(Scenario::UndeclaredParameter).expect_err("original case is refused");
    assert!(
        matches!(error, ValidationError::UnknownParameter { span, .. } if *span == fixture_span())
    );
}

#[test]
fn unknown_operation_keeps_name_and_span() {
    let error = &subject(Scenario::UnknownOperation).expect_err("original case is refused");
    assert!(
        matches!(error, ValidationError::UnknownOperation { span, .. } if *span == fixture_span())
    );
}

#[test]
fn call_without_required_argument_keeps_span() {
    let error = &subject(Scenario::MissingArgument).expect_err("original case is refused");
    assert!(matches!(error, ValidationError::MissingArgument { .. }));
}

#[test]
fn join_of_every_column_keeps_span() {
    let error = &subject(Scenario::JoinWithoutColumns).expect_err("original case is refused");
    assert!(matches!(error, ValidationError::JoinNeedsColumns { span } if *span == fixture_span()));
}

#[test]
fn step_error_names_the_origin_of_its_fragment() {
    let error = &subject(Scenario::LocatedStep).expect_err("original case is refused");
    assert!(matches!(error, ValidationError::Located { .. }));
}

#[test]
fn conflicting_declarations_reject_the_named_relation_at_the_request_span() {
    let why = subject(Scenario::IncompatibleNamed).expect_err("duplicate mismatched declarations");
    assert!(
        matches!(why, ValidationError::IncompatibleNamed { name, span } if name.as_ref() == "function" && span == fixture_span())
    );
}
