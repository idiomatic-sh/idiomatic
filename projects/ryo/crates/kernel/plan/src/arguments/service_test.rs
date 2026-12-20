//! Unit tests for primitive expansion call-argument consumers.
use crate::arguments::interface::ArgumentsServicePort;
use crate::arguments::types::{
    ArgKey, ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::lower_fixture;
use crate::deduplication::interface::DeduplicationServicePort;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use instrumentation::Off;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::OptionalColumn;
use ryo_operators::steps::types::StepNumber;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::ColumnName;

#[test]
fn argument_consumers_extract_step_text_column_and_whole() {
    let owner = ryo_plan::arguments::factory::new(Off);
    let mut args = GivenArgs {
        operator: OperatorSpelling("test-op"),
        arguments: vec![
            LoweredArg {
                name: ArgKey(String::from("from")),
                value: LoweredArgValue::Step(StepNumber::from(1_usize)),
            },
            LoweredArg {
                name: ArgKey(String::from("col")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("span"),
                ))),
            },
            LoweredArg {
                name: ArgKey(String::from("limit")),
                value: LoweredArgValue::Constant(PlanConstant::Number(PlanNumber::Whole(
                    WholeNumber::from(5_i64),
                ))),
            },
        ],
        written_inputs: vec![StepNumber::from(1_usize)],
    };
    assert_eq!(
        owner.has_arg(&args, ArgKeyRef("from")),
        GivenArgPresence::Present
    );
    assert_eq!(
        owner.take_step(&mut args, ArgKeyRef("from")).expect("step"),
        StepNumber::from(1_usize)
    );
    assert_eq!(
        owner
            .take_column(&mut args, ArgKeyRef("col"))
            .expect("col")
            .as_ref(),
        "span"
    );
    assert_eq!(
        i64::from(
            owner
                .take_whole(&mut args, ArgKeyRef("limit"))
                .expect("whole")
        ),
        5
    );
    let _missing = owner
        .take_text(&mut args, ArgKeyRef("absent"))
        .expect_err("absent arg");
}

#[test]
fn last_value_replaces_the_first_argument_without_changing_its_position() {
    let pack = lower_fixture::single_pack(
        "r0",
        "let result = project(columns=[\"id\"], from=source, columns=[\"file\", \"span\"]); emit result subject file key(span);",
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected parsed root")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("expected projection")
    };
    let log = TestEventLog::default();
    let owner = ryo_plan::arguments::factory::new(log.clone());
    let point = "ryo_plan::expansion::concepts::arguments::service::deduplicate_args";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.deduplicate_args(&call.arguments).0,
        vec![&call.arguments[2], &call.arguments[1]]
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

/// One named value under the same argument spelling for all reader checks.
fn given(value: LoweredArgValue) -> GivenArgs<'static> {
    GivenArgs {
        operator: OperatorSpelling("capture"),
        arguments: vec![LoweredArg {
            name: ArgKey(String::from("value")),
            value,
        }],
        written_inputs: Vec::new(),
    }
}

fn literal() -> LiteralText {
    LiteralText::from(String::from("span"))
}
fn column() -> ColumnName {
    ColumnName::from(String::from("span"))
}
fn text() -> PlanConstant {
    PlanConstant::Text(literal())
}
fn scalar() -> GivenArgs<'static> {
    given(LoweredArgValue::Constant(text()))
}
fn list() -> GivenArgs<'static> {
    given(LoweredArgValue::Constant(PlanConstant::List(vec![text()])))
}
fn input() -> GivenArgs<'static> {
    given(LoweredArgValue::Step(StepNumber::from(2_usize)))
}
fn refusal() -> PlanLoweringError {
    PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(String::from("capture")),
        argument: WrittenText::from(String::from("value")),
    }
}

#[test]
fn reading_preserves_the_argument_kind_and_refuses_wrong_values() {
    check(&super::factory::new(Off));
}

fn check(reader: &(impl ArgumentsServicePort + DeduplicationServicePort)) {
    let key = ArgKeyRef("value");
    let mut args = input();
    assert_eq!(reader.arg_err(&args, key), refusal());
    assert_eq!(reader.has_arg(&args, key), GivenArgPresence::Present);
    assert_eq!(
        reader.take_step(&mut args, key),
        Ok(StepNumber::from(2_usize))
    );
    assert_eq!(reader.has_arg(&args, key), GivenArgPresence::Absent);
    assert_eq!(reader.take_step(&mut args, key), Err(refusal()));
    assert_eq!(reader.take_constant(&mut scalar(), key), Ok(text()));
    assert_eq!(reader.take_constant(&mut input(), key), Err(refusal()));
    assert_eq!(reader.require_text(&args, key, text()), Ok(literal()));
    assert_eq!(
        reader.require_text(&args, key, PlanConstant::Absent),
        Err(refusal())
    );
    assert_eq!(reader.take_text(&mut scalar(), key), Ok(literal()));
    assert_eq!(reader.take_text(&mut input(), key), Err(refusal()));
    let expected = CaptureSeparator::Written(literal());
    assert_eq!(
        reader.take_capture_separator(&mut scalar(), key),
        Ok(expected)
    );
    assert_eq!(
        reader.take_capture_separator(&mut input(), key),
        Err(refusal())
    );
    assert_eq!(reader.take_column(&mut scalar(), key), Ok(column()));
    assert_eq!(reader.take_column(&mut input(), key), Err(refusal()));
    let selected = OptionalColumn::Written(column());
    assert_eq!(
        reader.take_optional_column(&mut scalar(), key),
        Ok(selected)
    );
    assert_eq!(
        reader.take_optional_column(&mut input(), key),
        Err(refusal())
    );
    assert_eq!(
        reader.take_texts(&mut list(), key),
        Ok(super::types::LiteralTexts(vec![literal()]))
    );
    assert_eq!(reader.take_texts(&mut scalar(), key), Err(refusal()));
    assert_eq!(
        reader.take_columns(&mut list(), key),
        Ok(super::types::ColumnNames(vec![column()]))
    );
    assert_eq!(reader.take_columns(&mut scalar(), key), Err(refusal()));
    let n = WholeNumber::from(3_i64);
    let mut number = given(LoweredArgValue::Constant(PlanConstant::Number(
        PlanNumber::Whole(n),
    )));
    assert_eq!(
        reader.take_whole(&mut number, key),
        Ok(WholeNumber::from(3_i64))
    );
    assert_eq!(reader.take_whole(&mut scalar(), key), Err(refusal()));
    let pack = lower_fixture::single_pack(
        "arg-order",
        "let rows = project(from=a, columns=[\"id\"], from=b); emit rows subject file key(id);",
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("parsed projection")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("project")
    };
    let writes = &call.arguments;
    assert_eq!(reader.deduplicate_args(writes).0, [&writes[2], &writes[1]]);
}
