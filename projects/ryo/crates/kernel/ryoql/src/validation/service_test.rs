//! Validate complete programs through the validation contract and the checker.

use super::errors::ValidationError;
use crate::cases::{catalog, checker, request};
use crate::{
    Call, Check as _, CheckError, Condition, Filter, ObservationName, OperationName, QueryOrigin,
    QuerySourceId, QuerySpan, StepName, WrittenEmit, WrittenLiteral, WrittenObservation,
    WrittenOperand, WrittenParameter, WrittenProgram, WrittenTest,
};
use crate::{Expression, RyoQlSyntaxService, Syntax as _, Validation as _, ValidationService};
use instrumentation::Off;
use ryo_operators::operator_catalog::service::OperatorCatalogService;
use ryo_relations::CatalogService;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

const SOURCE: &str = "let rows = select * from \"function\"; emit rows subject file key(span);";

fn validator<I>(kit: I) -> ValidationService<CatalogService, OperatorCatalogService<I>, I>
where
    I: instrumentation::Instruments,
{
    ValidationService::new(
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), kit.clone()),
        kit,
    )
}

fn valid_program() -> WrittenProgram {
    RyoQlSyntaxService::<crate::cases::Environment<Off>>::new(crate::cases::grammar(Off), Off)
        .read(SOURCE.into())
        .expect("valid step")
}

fn empty_program() -> WrittenProgram {
    WrittenProgram {
        linked: crate::Linking::Unlinked,
        imports: Vec::new(),
        origins: Vec::new(),
        fragment_contracts: Vec::new(),
        step_origins: std::collections::BTreeMap::new(),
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

#[test]
fn typed_source_and_emit_are_admitted() {
    let checked = checker(Off)
        .check(request(
            "let rows = select * from \"function\"; emit rows subject file key(span);",
            &catalog(&[]),
        ))
        .expect("original case succeeds");
    assert_eq!(checked.linked.steps.len(), 1);
}

#[test]
fn unknown_relation_keeps_name_and_span() {
    let error = checker(Off)
        .check(request(
            "let rows = select * from \"nothing\"; emit rows subject file key(span);",
            &catalog(&[]),
        ))
        .expect_err("unknown relation is refused");
    assert!(matches!(
        error,
        CheckError::Located { error, .. }
            if matches!(&*error, CheckError::UnknownRelation { name, .. } if name.as_ref() == "nothing")
    ));
    let direct = ValidationError::UnknownRelation {
        name: "nothing".to_owned().into(),
        span: fixture_span(),
    };
    assert!(matches!(direct, ValidationError::UnknownRelation { .. }));
}

#[test]
fn missing_emit_step_keeps_name_and_span() {
    let program = empty_program();
    let kit = instrumentation::recording::Recorder::default();
    let error = validator(kit.clone())
        .validate(&program, &request(SOURCE, &catalog(&[])))
        .expect_err("missing emit step is refused");
    let snapshot = kit.snapshot().expect("balanced output validation");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::validation::service::check_program_outputs"];
    assert_eq!(point.calls, 1);
    assert!(
        matches!(error, ValidationError::UnknownStep { name, span } if crate::program::service::spelling(&name) == "rows" && span == fixture_span())
    );
}

#[test]
fn duplicate_step_keeps_name_and_span() {
    let error = checker(Off)
        .check(request(
            "let rows = select * from \"function\"; let rows = select * from \"function\"; emit rows subject file key(span);",
            &catalog(&[]),
        ))
        .expect_err("duplicate step is refused");
    assert!(matches!(error, CheckError::Located { .. }));
    let direct = ValidationError::DuplicateStep {
        name: crate::StepSpelling::from(String::from("rows")),
        span: fixture_span(),
    };
    assert!(matches!(direct, ValidationError::DuplicateStep { .. }));
}

#[test]
fn blank_observation_keeps_span() {
    let mut program = valid_program();
    program.observations.push(observation(" \t"));
    let error = validator(Off)
        .validate(&program, &request(SOURCE, &catalog(&[])))
        .expect_err("blank observation is refused");
    assert!(matches!(error, ValidationError::BlankObservation { span } if span == fixture_span()));
}

#[test]
fn duplicate_observation_keeps_name_and_span() {
    let mut program = valid_program();
    let mut exported = observation("exported");
    exported.step = program.emit.step.clone();
    program.observations = vec![exported.clone(), exported];
    let error = validator(Off)
        .validate(&program, &request(SOURCE, &catalog(&[])))
        .expect_err("duplicate observation is refused");
    assert!(
        matches!(error, ValidationError::DuplicateObservation { name, span } if crate::program::service::spelling(&name) == "exported" && span == fixture_span())
    );
}

#[test]
fn undeclared_parameter_keeps_name_and_span() {
    let conditions = vec![Condition::Test(Filter {
        left: WrittenOperand::Parameter(WrittenParameter::from(String::from("limit"))),
        test: WrittenTest::Equal,
        right: WrittenOperand::Text(WrittenLiteral::from(String::from("x"))),
        span: fixture_span(),
    })];
    let mut program = valid_program();
    let Expression::Select(select) = &mut program.steps[0].expression else {
        panic!("expected select")
    };
    select.filters = conditions;
    let error = validator(Off)
        .validate(&program, &request(SOURCE, &catalog(&[])))
        .expect_err("undeclared parameter is refused");
    assert!(
        matches!(error, ValidationError::UnknownParameter { span, .. } if span == fixture_span())
    );
}

#[test]
fn unknown_operation_keeps_name_and_span() {
    let error = checker(Off)
        .check(request(
            "let rows = nothing(); emit rows subject file key(span);",
            &catalog(&[]),
        ))
        .expect_err("unknown operation is refused");
    assert!(matches!(error, CheckError::Located { .. }));
    let direct = ValidationError::UnknownOperation {
        name: OperationName::from(String::from("nothing")),
        span: fixture_span(),
    };
    assert!(matches!(direct, ValidationError::UnknownOperation { .. }));
}

#[test]
fn call_without_required_argument_keeps_span() {
    let call = Call {
        name: OperationName::from(String::from("span-bounds")),
        arguments: Vec::new(),
        span: fixture_span(),
    };
    let mut program = valid_program();
    program.steps[0].expression = Expression::Call(call);
    let error = validator(Off)
        .validate(&program, &request(SOURCE, &catalog(&[])))
        .expect_err("missing required argument is refused");
    assert!(matches!(error, ValidationError::MissingArgument { .. }));
}

#[test]
fn join_of_every_column_keeps_span() {
    let error = checker(Off)
        .check(request(
            "let rows = select * from \"function\" as l join \"function\" as r on l.file = r.file; emit rows subject file key(span);",
            &catalog(&[]),
        ))
        .expect_err("select * on join is refused");
    assert!(matches!(error, CheckError::Located { .. }));
    let direct = ValidationError::JoinNeedsColumns {
        span: fixture_span(),
    };
    assert!(matches!(direct, ValidationError::JoinNeedsColumns { .. }));
}

#[test]
fn step_error_names_the_origin_of_its_fragment() {
    let origin = QueryOrigin {
        source_id: QuerySourceId::from(crate::QueryView::from("module")),
        span: fixture_span(),
        trace: Vec::new().into(),
    };
    let located = super::errors::attributed(
        ValidationError::UnknownRelation {
            name: "nothing".to_owned().into(),
            span: fixture_span(),
        },
        Some(&origin),
    );
    assert!(matches!(located, ValidationError::Located { .. }));
}

#[test]
fn conflicting_declarations_reject_the_named_relation_at_the_request_span() {
    let mut declarations = Vec::new();
    for kind in [CellKind::Span, CellKind::File] {
        declarations.push(crate::NamedRelationSchema {
            name: "function".to_owned().into(),
            columns: vec![ShapeColumn {
                name: "column".to_owned().into(),
                kind,
            }],
        });
    }
    let mut input = request(SOURCE, &catalog(&[]));
    input.named = declarations;
    let program = valid_program();
    let why = validator(Off)
        .validate(&program, &input)
        .expect_err("duplicate mismatched declarations");
    let root_span = crate::cases::span(0, SOURCE.len());
    assert!(
        matches!(why, ValidationError::IncompatibleNamed { name, span } if name.as_ref() == "function" && span == root_span)
    );
    input.named.clear();
    assert_eq!(
        validator(Off)
            .validate(&program, &input)
            .expect("catalog owns function when no named schema does"),
        Vec::<crate::PlanParameter>::new()
    );
    let unknown =
        "let rows = project(from=missing, columns=[file]); emit rows subject file key(span);";
    let missing =
        RyoQlSyntaxService::<crate::cases::Environment<Off>>::new(crate::cases::grammar(Off), Off)
            .read(unknown.into())
            .expect("a well-formed projection");
    let missing_err = validator(Off)
        .validate(&missing, &request(unknown, &catalog(&[])))
        .expect_err("unknown step must be refused");
    assert!(
        matches!(missing_err, ValidationError::UnknownStep { .. }),
        "expected UnknownStep refusal, got {missing_err:?}"
    );
}

#[test]
fn invalid_parameter_type_keeps_the_written_type_and_declaration_span() {
    let source = format!("param p: set<>; {SOURCE}");
    let program =
        RyoQlSyntaxService::<crate::cases::Environment<Off>>::new(crate::cases::grammar(Off), Off)
            .read(source.as_str().into())
            .expect("a syntactically valid declaration");
    let error = validator(Off)
        .validate(&program, &request(&source, &catalog(&[])))
        .expect_err("unsupported parameter type");
    assert!(
        matches!(error, ValidationError::UnknownParameterType { kind, span }
        if crate::program::service::spelling(&kind) == "set<>" && span == program.parameters[0].span)
    );
    assert!(matches!(
        checker(Off).check(request(&source, &catalog(&[]))).expect_err("invalid declaration"),
        CheckError::Invalid { span, message }
            if span == program.parameters[0].span && message.to_string() == "no parameter type `set<>`"
    ));
}
