//! Lowered calls and independently specified answers for the public planning ports.
use instrumentation::Off;
use ryo_operators::{
    CapturedText, ConstantEntry, ConstantEntryKey, ConstantRow, LiteralText, OperatorCall,
    OperatorLookup, OperatorName, PlanConstant, ProjectArguments, SpanBoundsArguments, StepNumber,
};
use ryo_plan::arguments::types::{
    ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use ryo_ryoql::parse::interface::ParseServicePort as _;
use ryo_ryoql::{
    Argument, Expression, ProgramIdentityService, ProgramLineService, ProgramTextService,
    QuerySyntaxService, QueryText, QueryTokensService, RuleProgram, RuleText, RyoQlSyntaxEnv,
    RyoQlSyntaxService,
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

/// Environment wiring `ryo_ryoql::RyoQlSyntaxService` for fixture parsing.
pub(crate) struct FixtureSyntaxEnv;

impl RyoQlSyntaxEnv for FixtureSyntaxEnv {
    type Documents = ProgramTextService<
        ProgramLineService<
            QuerySyntaxService<QueryTokensService<Self::Instruments>, Self::Instruments>,
            QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

/// Parse one rule string through `ryo_ryoql::factory::new`.
pub(crate) fn parse_rule(source: &str) -> RuleProgram {
    let parser = ryo_ryoql::factory::new(
        RyoQlSyntaxService::<FixtureSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let rule_text = RuleText::Written(QueryText::from(source.to_owned()));
    parser
        .rules(&[&rule_text])
        .into_iter()
        .next()
        .expect("one parsed rule")
}

/// Wire the grammar for this fixture.
pub(crate) const fn grammar() -> <FixtureSyntaxEnv as RyoQlSyntaxEnv>::Documents {
    ProgramTextService::new(
        ProgramLineService::new(
            QuerySyntaxService::new(QueryTokensService::new(Off), Off),
            QueryTokensService::new(Off),
            Off,
        ),
        ProgramIdentityService::new(Off),
        Off,
    )
}

/// The projection follows the input select in the repeated-argument control.
pub(crate) fn projection_arguments(source: &str) -> Vec<Argument> {
    let RuleProgram::Parsed(parsed) = parse_rule(source) else {
        panic!("parsed projection")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[1].expression else {
        panic!("projection call")
    };
    call.arguments.clone()
}
