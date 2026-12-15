//! Unit tests for structured operator argument parsers during expansion.

use crate::expansion::concepts::state::types::{
    ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::{ArgumentsService, ParseArguments as _, ParsersService};
use ryo_operators::{AsOfBound, Direction, LiteralText, PlanConstant};

#[test]
fn parsers_decode_axis_direction_and_bound() {
    let kit = instrumentation::Off;
    let owner = ParsersService::new(ArgumentsService::new(kit), kit);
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
    use crate::cases::{TestEventLog, count_enters, count_leaves};
    use crate::lower::types::PlanLoweringError;
    use ryo_table::table::types::ColumnName;
    let log = TestEventLog::default();
    let owner = ParsersService::new(ArgumentsService::new(log.clone()), log.clone());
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
