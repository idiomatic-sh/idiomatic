//! Unit tests for structured operator argument parsers during expansion.
use crate::arguments::types::{ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling};
use crate::captures::interface::CapturesServicePort;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::parsers::interface::ParsersServicePort;
use instrumentation::Off;
use ryo_operators::compare::types::ConstantEntry;
use ryo_operators::compare::types::ConstantEntryKey;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::AsOfBound;
use ryo_operators::operands::types::CapturedText;
use ryo_operators::operands::types::ConstantRow;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::EdgeKeys;
use ryo_operators::operands::types::ExtendedValue;
use ryo_operators::operands::types::OrderComparison;
use ryo_operators::operands::types::OrderKind;
use ryo_operators::operands::types::OutputColumn;
use ryo_operators::operands::types::Side;
use ryo_operators::operands::types::SortDirection;
use ryo_operators::operator_catalog::types::EdgeArguments;
use ryo_operators::operator_catalog::types::GroupOrderArguments;
use ryo_table::table::types::ColumnName;

#[test]
fn parsers_decode_axis_direction_and_bound() {
    let kit = Off;
    let owner = ryo_plan::parsers::factory::new(ryo_plan::arguments::factory::new(kit), kit);
    let mut args = GivenArgs {
        operator: OperatorSpelling("as-of"),
        arguments: vec![
            LoweredArg {
                name: ArgKey(String::from("direction")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("ancestor"),
                ))),
            },
            LoweredArg {
                name: ArgKey(String::from("bound")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("at-or-before"),
                ))),
            },
        ],
        written_inputs: Vec::new(),
    };
    assert_eq!(
        owner.take_direction(&mut args).expect("direction"),
        Direction::Ancestor
    );
    assert_eq!(
        owner.take_bound(&mut args).expect("bound"),
        AsOfBound::AtOrBefore
    );
}

#[test]
fn malformed_rows_refuse_the_from_argument_before_returning_any_cells() {
    let log = TestEventLog::default();
    let owner = ryo_plan::parsers::factory::new(
        ryo_plan::arguments::factory::new(log.clone()),
        log.clone(),
    );
    let point = "ryo_plan::expansion::concepts::parsers::service::take_constant_rows";
    assert_eq!(count_enters(&log.events(), point), 0);
    let columns = [ColumnName::from("name".to_owned())];
    let invalid = [
        PlanConstant::Absent,
        PlanConstant::List(vec![PlanConstant::Map(Vec::new())]),
        PlanConstant::List(vec![PlanConstant::List(Vec::new())]),
        PlanConstant::List(vec![PlanConstant::List(vec![PlanConstant::Absent])]),
        PlanConstant::List(vec![PlanConstant::Absent]),
    ];
    let count = invalid.len();
    for value in invalid {
        let mut given = GivenArgs {
            operator: OperatorSpelling("rows"),
            arguments: vec![LoweredArg {
                name: ArgKey("from".to_owned()),
                value: LoweredArgValue::Constant(value),
            }],
            written_inputs: Vec::new(),
        };
        assert!(
            matches!(owner.take_constant_rows(&mut given,&columns),Err(PlanLoweringError::OperatorArgument{operator,argument}) if operator.as_ref()=="rows" && argument.as_ref()=="from")
        );
    }
    assert_eq!(count_enters(&log.events(), point), count);
    assert_eq!(count_leaves(&log.events(), point), count);
}

fn column(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}
fn literal(name: &str) -> LiteralText {
    LiteralText::from(name.to_owned())
}
fn text(name: &str) -> PlanConstant {
    PlanConstant::Text(literal(name))
}
fn words(names: &[&str]) -> PlanConstant {
    PlanConstant::List(names.iter().map(|word| text(word)).collect())
}
fn mapped(value: PlanConstant) -> PlanConstant {
    PlanConstant::Map(vec![ConstantEntry {
        key: ConstantEntryKey::from(String::from("id")),
        value,
    }])
}
fn value(key: &str, item: PlanConstant) -> LoweredArg {
    LoweredArg {
        name: ArgKey(key.to_owned()),
        value: LoweredArgValue::Constant(item),
    }
}
fn input(key: &str) -> LoweredArg {
    LoweredArg {
        name: ArgKey(key.to_owned()),
        value: LoweredArgValue::Step(3_usize.into()),
    }
}
fn given(arguments: Vec<LoweredArg>) -> GivenArgs<'static> {
    GivenArgs {
        operator: OperatorSpelling("test"),
        arguments,
        written_inputs: Vec::new(),
    }
}
fn one(key: &str, item: PlanConstant) -> GivenArgs<'static> {
    given(vec![value(key, item)])
}
fn refusal(key: &str) -> PlanLoweringError {
    PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(String::from("test")),
        argument: WrittenText::from(key.to_owned()),
    }
}

#[test]
fn decode_structured_arguments_and_reject_wrong_shapes() {
    check(&super::factory::new(
        ryo_plan::arguments::factory::new(Off),
        Off,
    ));
}

fn check(parser: &(impl ParsersServicePort + CapturesServicePort)) {
    let mut args = one("direction", text("ancestor"));
    assert_eq!(parser.take_direction(&mut args), Ok(Direction::Ancestor));
    assert_eq!(parser.take_direction(&mut args), Err(refusal("direction")));
    let mut bound = one("bound", text("before"));
    assert_eq!(parser.take_bound(&mut bound), Ok(AsOfBound::Before));
    assert_eq!(parser.take_bound(&mut bound), Err(refusal("bound")));
    let mut output = one("output", mapped(words(&["right", "node"])));
    let columns = vec![OutputColumn {
        name: column("id"),
        side: Side::Right,
        column: column("node"),
    }];
    assert_eq!(
        parser.take_output_columns(&mut output),
        Ok(super::types::OutputColumns(columns))
    );
    assert_eq!(
        parser.take_output_columns(&mut output),
        Err(refusal("output"))
    );
    let mut values = one("values", mapped(text("name")));
    let extended = vec![ExtendedValue {
        name: column("id"),
        value: text("name"),
    }];
    assert_eq!(
        parser.take_extended_values(&mut values),
        Ok(super::types::ExtendedValues(extended))
    );
    assert_eq!(
        parser.take_extended_values(&mut values),
        Err(refusal("values"))
    );
    let mut rows = one("from", PlanConstant::List(vec![mapped(text("x"))]));
    let expected = vec![ConstantRow {
        cells: vec![literal("x")],
    }];
    let header = [column("id")];
    assert_eq!(
        parser.take_constant_rows(&mut rows, &header),
        Ok(super::types::ConstantRows(expected))
    );
    assert_eq!(
        parser.take_constant_rows(&mut rows, &header),
        Err(refusal("from"))
    );
    let mut edges = given(vec![
        input("edges"),
        value("source", text("a")),
        value("destination", text("b")),
    ]);
    let graph = EdgeArguments {
        edges: 3_usize.into(),
        source: column("a"),
        destination: column("b"),
        keys: EdgeKeys::Unwritten,
    };
    assert_eq!(parser.take_edges(&mut edges), Ok(graph));
    assert_eq!(parser.take_edges(&mut edges), Err(refusal("edges")));
    let mut group = given(vec![
        input("from"),
        value("keys", words(&["file"])),
        value("order", text("span")),
    ]);
    let ordered = GroupOrderArguments {
        from: 3_usize.into(),
        keys: vec![column("file")],
        order: column("span"),
    };
    assert_eq!(parser.take_group_order(&mut group), Ok(ordered));
    assert_eq!(parser.take_group_order(&mut group), Err(refusal("from")));
    let mut by = one("by", PlanConstant::List(vec![words(&["id", "text"])]));
    let comparisons = vec![OrderComparison {
        column: column("id"),
        kind: OrderKind::Text,
        direction: SortDirection::Ascending,
    }];
    assert_eq!(
        parser.take_order_by(&mut by),
        Ok(super::types::OrderComparisons(comparisons))
    );
    assert_eq!(parser.take_order_by(&mut by), Err(refusal("by")));
    let mut captures = one("capture-texts", mapped(text("node")));
    let mapping = vec![CapturedText {
        group: column("id"),
        output: column("node"),
    }];
    assert_eq!(
        parser.take_capture_texts(&mut captures),
        Ok(crate::captures::types::CapturedTexts(mapping))
    );
    let mut invalid = one("capture-texts", text("bad"));
    assert_eq!(
        parser.take_capture_texts(&mut invalid),
        Err(refusal("capture-texts"))
    );
}
