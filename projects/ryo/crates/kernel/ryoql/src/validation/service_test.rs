//! Validate complete programs through the validation contract and the checker.
use super::errors::ValidationError;
use crate::cases_test as cases;
use crate::check::errors::CheckError;
use crate::check::interface::CheckServicePort as _;
use crate::check::types::NamedRelationSchema;
use crate::program::types::WrittenEmit;
use crate::program::types::WrittenObservation;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Filter;
use crate::query_syntax::types::WrittenOperand;
use crate::query_syntax::types::WrittenTest;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::ObservationName;
use crate::query_tokens::types::OperationName;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenParameter;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use crate::validation::interface::ValidationServicePort;
use instrumentation::Instruments;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;
use ryo_table::table::types::ShapeColumn;
use std::collections::BTreeMap;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

const SOURCE: &str = "let rows = select * from \"function\"; emit rows subject file key(span);";

fn validator<I>(kit: I) -> impl ValidationServicePort
where
    I: Instruments,
{
    crate::validation::factory::new(
        cases::relations(kit.clone()),
        cases::operators(kit.clone()),
        kit,
    )
}

fn valid_program() -> WrittenProgram {
    crate::ryo_ql_syntax::factory::new(cases::grammar(Off), Off)
        .read(SOURCE.into())
        .expect("valid step")
}

fn empty_program() -> WrittenProgram {
    WrittenProgram {
        linked: Linking::Unlinked,
        imports: Vec::new(),
        origins: Vec::new(),
        fragment_contracts: Vec::new(),
        step_origins: BTreeMap::new(),
        observations: Vec::new(),
        emit_origin: Attribution::Unlocated,
        parameters: Vec::new(),
        steps: Vec::new(),
        emit: WrittenEmit {
            step: StepName(
                StepSpelling::from(String::from("rows")),
                StepIdentified::Unassigned,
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
            StepSpelling::from(String::from("rows")),
            StepIdentified::Unassigned,
        ),
        name: ObservationName::from(String::from(name)),
        span: fixture_span(),
        origin: Attribution::Unlocated,
    }
}

#[test]
fn typed_source_and_emit_are_admitted() {
    let checked = cases::checker(Off)
        .check(cases::request(
            "let rows = select * from \"function\"; emit rows subject file key(span);",
            &cases::catalog(&[]),
        ))
        .expect("original case succeeds");
    assert_eq!(checked.linked.steps.len(), 1);
}

#[test]
fn unknown_relation_keeps_name_and_span() {
    let error = cases::checker(Off)
        .check(cases::request(
            "let rows = select * from \"nothing\"; emit rows subject file key(span);",
            &cases::catalog(&[]),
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
    let kit = Recorder::default();
    let error = validator(kit.clone())
        .validate(&program, &cases::request(SOURCE, &cases::catalog(&[])))
        .expect_err("missing emit step is refused");
    let snapshot = kit.snapshot().expect("balanced output validation");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::validation::service::check_program_outputs"];
    assert_eq!(point.calls, 1);
    assert!(
        matches!(error, ValidationError::UnknownStep { name, span } if name.as_ref() == "rows" && span == fixture_span())
    );
}

#[test]
fn duplicate_step_keeps_name_and_span() {
    let error = cases::checker(Off)
        .check(cases::request(
            "let rows = select * from \"function\"; let rows = select * from \"function\"; emit rows subject file key(span);",
            &cases::catalog(&[]),
        ))
        .expect_err("duplicate step is refused");
    assert!(matches!(error, CheckError::Located { .. }));
    let direct = ValidationError::DuplicateStep {
        name: StepSpelling::from(String::from("rows")),
        span: fixture_span(),
    };
    assert!(matches!(direct, ValidationError::DuplicateStep { .. }));
}

#[test]
fn blank_observation_keeps_span() {
    let mut program = valid_program();
    program.observations.push(observation(" \t"));
    let error = validator(Off)
        .validate(&program, &cases::request(SOURCE, &cases::catalog(&[])))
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
        .validate(&program, &cases::request(SOURCE, &cases::catalog(&[])))
        .expect_err("duplicate observation is refused");
    assert!(
        matches!(error, ValidationError::DuplicateObservation { name, span } if name.as_ref() == "exported" && span == fixture_span())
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
        .validate(&program, &cases::request(SOURCE, &cases::catalog(&[])))
        .expect_err("undeclared parameter is refused");
    assert!(
        matches!(error, ValidationError::UnknownParameter { span, .. } if span == fixture_span())
    );
}

#[test]
fn unknown_operation_keeps_name_and_span() {
    let error = cases::checker(Off)
        .check(cases::request(
            "let rows = nothing(); emit rows subject file key(span);",
            &cases::catalog(&[]),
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
        .validate(&program, &cases::request(SOURCE, &cases::catalog(&[])))
        .expect_err("missing required argument is refused");
    assert!(matches!(error, ValidationError::MissingArgument { .. }));
}

#[test]
fn join_of_every_column_keeps_span() {
    let error = cases::checker(Off)
        .check(cases::request(
            "let rows = select * from \"function\" as l join \"function\" as r on l.file = r.file; emit rows subject file key(span);",
            &cases::catalog(&[]),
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
        source_id: QuerySourceId::from(QueryView::from("module")),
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
        declarations.push(NamedRelationSchema {
            name: "function".to_owned().into(),
            columns: vec![ShapeColumn {
                name: "column".to_owned().into(),
                kind,
            }],
        });
    }
    let mut input = cases::request(SOURCE, &cases::catalog(&[]));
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
            .expect("catalog owns function when no named schema does")
            .0,
        Vec::<crate::check::types::PlanParameter>::new()
    );
    let unknown =
        "let rows = project(from=missing, columns=[file]); emit rows subject file key(span);";
    let missing = crate::ryo_ql_syntax::factory::new(cases::grammar(Off), Off)
        .read(unknown.into())
        .expect("a well-formed projection");
    let missing_err = validator(Off)
        .validate(&missing, &cases::request(unknown, &cases::catalog(&[])))
        .expect_err("unknown step must be refused");
    assert!(
        matches!(missing_err, ValidationError::UnknownStep { .. }),
        "expected UnknownStep refusal, got {missing_err:?}"
    );
}

#[test]
fn invalid_parameter_type_keeps_the_written_type_and_declaration_span() {
    let source = format!("param p: set<>; {SOURCE}");
    let program = crate::ryo_ql_syntax::factory::new(cases::grammar(Off), Off)
        .read(source.as_str().into())
        .expect("a syntactically valid declaration");
    let error = validator(Off)
        .validate(&program, &cases::request(&source, &cases::catalog(&[])))
        .expect_err("unsupported parameter type");
    assert!(
        matches!(error, ValidationError::UnknownParameterType { kind, span }
        if kind.as_ref() == "set<>" && span == program.parameters[0].span)
    );
    assert!(matches!(
        cases::checker(Off).check(cases::request(&source, &cases::catalog(&[]))).expect_err("invalid declaration"),
        CheckError::Invalid { span, message }
            if span == program.parameters[0].span && message.to_string() == "no parameter type `set<>`"
    ));
}
