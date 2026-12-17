//! Unit tests for lowering `join(...)` sugar calls into two-source `Select` steps.

use super::interface::JoinServicePort;
use crate::arguments::types::OperatorSpelling;
use crate::cases;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::concepts::state;
use crate::expansion::concepts::state::types::ProgramScope;
use crate::expansion::concepts::{fragment_statements, select_conditions};
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::ExpandedFailure;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use instrumentation::Off;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::steps::types::StepNumber;

use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_ryoql::query_syntax::types::Expression;
use ryo_table::table::types::ColumnName;

#[test]
fn lower_join_call_lowers_two_relation_inputs_into_select() {
    let source = "let j = join(left=\"syntax-tree\", right=\"comment\", left-on=[\"file\"], right-on=[\"file\"], output={id: [\"left\", \"id\"], file: [\"left\", \"file\"], span: [\"left\", \"span\"]});\n\
                  emit j subject \"file\" key(\"span\");";
    let checked = cases::check_query(source);
    let Expression::Call(call) = &checked.linked.steps[0].expression else {
        panic!("expected join call");
    };
    let log = TestEventLog::default();
    let conditions = select_conditions::factory::new(log.clone());
    let owner = super::factory::new(
        log.clone(),
        conditions.clone(),
        fragment_statements::factory::new(
            log.clone(),
            conditions,
            state::factory::new(log.clone()),
        ),
    );
    let point = "ryo_plan::expansion::concepts::join::service::lower_join_select";
    assert_eq!(count_enters(&log.events(), point), 0);
    let direct = owner
        .lower_join_select(
            OperatorSpelling("join"),
            StepNumber::from(0_usize),
            StepNumber::from(1_usize),
            &call.arguments,
            &ProgramScope::default(),
        )
        .expect("direct join select");
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert!(matches!(
        direct,
        OperatorCall::Select(select) if select.sources.len() == 2
    ));

    let pack = lower_fixture::single_pack("join-rule", source);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    assert!(expanded.unplanned.is_empty(), "{:?}", expanded.unplanned);
    assert!(expanded.steps[..].iter().any(|step_call| matches!(
        step_call,
        OperatorCall::Select(select) if select.sources.len() == 2
    )));
}

#[test]
fn join_refuses_missing_keys_and_unequal_key_counts() {
    let pack = lower_fixture::single_pack(
        "r0",
        r#"let pair=join(left="syntax-tree", right="comment", left-on=["file"], right-on=["file","id"], output={span:["right","span"]}); emit pair subject span key(span);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected parsed root")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("expected join call")
    };
    let log = TestEventLog::default();
    let conditions = select_conditions::factory::new(log.clone());
    let owner = super::factory::new(
        log.clone(),
        conditions.clone(),
        fragment_statements::factory::new(
            log.clone(),
            conditions,
            state::factory::new(log.clone()),
        ),
    );
    let lower = |args: &[Argument]| {
        owner.lower_join_select(
            OperatorSpelling("join"),
            StepNumber::from(0_usize),
            StepNumber::from(1_usize),
            args,
            &ProgramScope::default(),
        )
    };
    assert!(
        matches!(lower(&[]),Err(ExpandedFailure::Lowering(PlanLoweringError::NotGiven(name))) if name.as_ref()=="left-on")
    );
    assert!(
        matches!(lower(&call.arguments),Err(ExpandedFailure::Lowering(PlanLoweringError::OperatorArgument{argument,..})) if argument.as_ref()=="right-on")
    );
    let point = "ryo_plan::expansion::concepts::join::service::lower_join_select";
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}

#[test]
fn unkeyed_join_keeps_the_requested_source_and_requires_key_lists() {
    let conditions = select_conditions::factory::new(Off);
    check(&super::factory::new(
        Off,
        conditions.clone(),
        fragment_statements::factory::new(Off, conditions, state::factory::new(Off)),
    ));
}
fn check(service: &impl JoinServicePort) {
    let pack = lower_fixture::single_pack(
        "pair",
        r#"let j = join(left="syntax-tree",right="comment",left-on=[],right-on=[],output={id:["left","id"]}); emit j subject id key(id);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("parsed join")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("join")
    };
    let left = StepNumber::from(0_usize);
    let right = StepNumber::from(1_usize);
    let scope = ProgramScope::default();
    let expected = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: left,
                alias: SourceAlias::Written(AliasName::from(String::from("l"))),
            },
            SelectSource {
                step: right,
                alias: SourceAlias::Written(AliasName::from(String::from("r"))),
            },
        ],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: ColumnName::from(String::from("id")),
                value: PlanExpression::Column(ExpressionColumn {
                    column: ColumnName::from(String::from("id")),
                    alias: SourceAlias::Written(AliasName::from(String::from("l"))),
                }),
            }]
            .into(),
        ),
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    assert_eq!(
        service.lower_join_select(
            OperatorSpelling("join"),
            left,
            right,
            &call.arguments,
            &scope
        ),
        Ok(expected)
    );
    let error = ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
        String::from("left-on"),
    )));
    assert_eq!(
        service.lower_join_select(OperatorSpelling("join"), left, right, &[], &scope),
        Err(error)
    );
}

#[test]
fn join_preserves_the_order_and_left_association_of_three_key_pairs() {
    let pack = lower_fixture::single_pack(
        "pair",
        r#"let j = join(left="syntax-tree",right="comment",left-on=["file","id","span"],right-on=["file","node","span"],output={id:["left","id"]}); emit j subject id key(id);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected a parsed rule")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("expected a join call")
    };
    let conditions = select_conditions::factory::new(Off);
    let service = super::factory::new(
        Off,
        conditions.clone(),
        fragment_statements::factory::new(Off, conditions, state::factory::new(Off)),
    );
    let OperatorCall::Select(select) = service
        .lower_join_select(
            OperatorSpelling("join"),
            StepNumber::from(0_usize),
            StepNumber::from(1_usize),
            &call.arguments,
            &ProgramScope::default(),
        )
        .expect("three matching key pairs")
    else {
        panic!("expected a select")
    };
    let column = |alias: &str, name: &str| {
        PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from(name.to_owned()),
            alias: SourceAlias::Written(AliasName::from(alias.to_owned())),
        })
    };
    let equals = |left: &str, right: &str| {
        PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(column("l", left)),
            right: Box::new(column("r", right)),
        })
    };
    let expected = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::And(ExpressionPair {
            left: Box::new(equals("file", "file")),
            right: Box::new(equals("id", "node")),
        })),
        right: Box::new(equals("span", "span")),
    });
    assert_eq!(select.condition, RowCondition::Tested(expected.into()));
}
