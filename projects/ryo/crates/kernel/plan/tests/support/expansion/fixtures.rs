//! Lowered calls and independently specified answers for the public planning ports.

use crate::graph as setup;
use instrumentation::Off;
use ryo_operators::compare::types::ConstantEntry;
use ryo_operators::compare::types::ConstantEntryKey;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::CapturedText;
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorLookup;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::SpanBoundsArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::arguments::types::ArgKey;
use ryo_plan::arguments::types::GivenArgs;
use ryo_plan::arguments::types::LoweredArg;
use ryo_plan::arguments::types::LoweredArgValue;
use ryo_plan::arguments::types::OperatorSpelling;
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_ryoql::query_tokens::types::QueryText;
use ryo_ryoql::{
    check::{
        interface::CheckServicePort as _,
        types::{CheckedQuery, QueryRequest},
    },
    ryo_ql_syntax::schema::RyoQlQuery,
};
use ryo_table::table::types::ColumnName;

fn column(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}
fn literal(word: &str) -> LiteralText {
    LiteralText::from(word.to_owned())
}
fn text(word: &str) -> PlanConstant {
    PlanConstant::Text(literal(word))
}
fn constant(name: &str, value: PlanConstant) -> LoweredArg {
    LoweredArg {
        name: ArgKey(name.to_owned()),
        value: LoweredArgValue::Constant(value),
    }
}
fn source() -> LoweredArg {
    LoweredArg {
        name: ArgKey(String::from("from")),
        value: LoweredArgValue::Step(StepNumber::from(3_usize)),
    }
}

pub(crate) fn projection_of(
    columns: &[&str],
) -> (GivenArgs<'static>, OperatorLookup, OperatorCall) {
    let given = GivenArgs {
        operator: OperatorSpelling("project"),
        arguments: vec![
            source(),
            constant(
                "columns",
                PlanConstant::List(columns.iter().map(|name| text(name)).collect()),
            ),
        ],
        written_inputs: vec![StepNumber::from(3_usize)],
    };
    let expected = OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(3_usize),
        columns: columns.iter().map(|name| column(name)).collect(),
    });
    (
        given,
        OperatorLookup::Named(OperatorName::Project),
        expected,
    )
}
pub(crate) fn bounds() -> (GivenArgs<'static>, OperatorName, OperatorCall) {
    let given = GivenArgs {
        operator: OperatorSpelling("span-bounds"),
        arguments: vec![
            source(),
            constant("span", text("span")),
            constant("start-output", text("lo")),
            constant("end-output", text("hi")),
        ],
        written_inputs: vec![StepNumber::from(3_usize)],
    };
    let expected = OperatorCall::SpanBounds(SpanBoundsArguments {
        from: StepNumber::from(3_usize),
        span: column("span"),
        start_output: column("lo"),
        end_output: column("hi"),
    });
    (given, OperatorName::SpanBounds, expected)
}
fn entry(key: &str, value: &str) -> ConstantEntry {
    ConstantEntry {
        key: ConstantEntryKey::from(key.to_owned()),
        value: text(value),
    }
}
pub(crate) fn rows() -> (GivenArgs<'static>, [ColumnName; 2], Vec<ConstantRow>) {
    let rows = PlanConstant::List(vec![
        PlanConstant::Map(vec![entry("key", "first"), entry("word", "module")]),
        PlanConstant::List(vec![text("other"), text("second")]),
    ]);
    let given = GivenArgs {
        operator: OperatorSpelling("rows"),
        arguments: vec![constant("from", rows)],
        written_inputs: Vec::new(),
    };
    let expected = vec![
        ConstantRow {
            cells: vec![literal("module"), literal("first")],
        },
        ConstantRow {
            cells: vec![literal("other"), literal("second")],
        },
    ];
    (given, [column("word"), column("key")], expected)
}
pub(crate) fn captures() -> (GivenArgs<'static>, Vec<CapturedText>) {
    let map = PlanConstant::Map(vec![entry("id", "node")]);
    let given = GivenArgs {
        operator: OperatorSpelling("source-matches"),
        arguments: vec![constant("capture-texts", map)],
        written_inputs: Vec::new(),
    };
    let expected = vec![CapturedText {
        group: column("id"),
        output: column("node"),
    }];
    (given, expected)
}

/// Parse one rule string through `ryo_ryoql::factory::new`.
pub(crate) fn parse_rule(source: &str) -> RuleProgram {
    let parser = ryo_ryoql::factory::new(setup::reader(Off), Off);
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .0
        .into_iter()
        .next()
        .expect("one parsed rule")
}

pub(crate) fn projection_arguments(source: &str) -> Vec<Argument> {
    let RuleProgram::Parsed(parsed) = parse_rule(source) else {
        panic!("parsed projection")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[1].expression else {
        panic!("projection call")
    };
    call.arguments.clone()
}

/// Standalone query with a known two-column output.
pub(crate) fn sample_query() -> CheckedQuery {
    let query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let n = select file, span from \"syntax-tree\";\nemit n subject \"file\" key(\"span\");",
    )))
    .expect("valid query text");
    setup::checker(Off)
        .check(QueryRequest {
            text: query,
            named: Vec::new(),
            hosted: Vec::new(),
            observations: Vec::new(),
        })
        .expect("checked query")
}
