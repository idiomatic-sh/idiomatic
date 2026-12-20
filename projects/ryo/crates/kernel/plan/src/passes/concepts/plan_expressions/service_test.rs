//! Unit tests for pass expression and column-mention walks.

use super::interface::PlanExpressionsServicePort;
use super::types::{ColumnTarget, MarkCount, Mention, ReadAlias};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::expansion::types::Steps;
use hashbrown::HashSet;
use instrumentation::Off;
use ryo_operators::compare::types::AliasName;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SpanBoundsArguments;
use ryo_operators::steps::types::StepNumber;

use ryo_table::table::types::ColumnName;
use ryo_tree::tree_read::types::Presence;

#[test]
fn expression_walks_collect_aliases_and_conjuncts() {
    check(&super::factory::new(Off));
}

fn check(service: &impl PlanExpressionsServicePort) {
    let col_a = PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(AliasName::from(String::from("l"))),
        column: ColumnName::from(String::from("id")),
    });
    let col_b = PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(AliasName::from(String::from("r"))),
        column: ColumnName::from(String::from("parent")),
    });
    let both = PlanExpression::And(ExpressionPair {
        left: Box::new(col_a.clone()),
        right: Box::new(col_b.clone()),
    });
    assert_eq!(service.conjuncts(&both).0, [&col_a, &col_b]);
    assert_eq!(
        service.aliases_read(&both),
        HashSet::from([
            ReadAlias::Named(AliasName::from(String::from("l"))),
            ReadAlias::Named(AliasName::from(String::from("r")))
        ])
    );
    assert_eq!(
        ReadAlias::from(&SourceAlias::Unwritten),
        ReadAlias::Unaliased
    );
    assert_eq!(
        ReadAlias::from(&PlanConstant::Text(LiteralText::from(String::from("l")))),
        ReadAlias::Named(AliasName::from(String::from("l")))
    );
    let right_aliases = [ReadAlias::Named(AliasName::from(String::from("r")))];
    assert_eq!(
        service.reads_column(
            &both,
            ColumnTarget("parent"),
            &right_aliases,
            Presence::Absent
        ),
        Mention::Found
    );
    assert_eq!(
        service.reads_column(&both, ColumnTarget("id"), &right_aliases, Presence::Absent),
        Mention::Absent
    );

    let legacy = PlanExpression::Literal(PlanConstant::List(vec![
        PlanConstant::Text(LiteralText::from(String::from("col"))),
        PlanConstant::Text(LiteralText::from(String::from("parent"))),
        PlanConstant::Absent,
    ]));
    assert_eq!(
        service.reads_column(
            &legacy,
            ColumnTarget("parent"),
            &right_aliases,
            Presence::Present
        ),
        Mention::Found
    );
    assert_eq!(
        service.reads_column(
            &legacy,
            ColumnTarget("parent"),
            &right_aliases,
            Presence::Absent
        ),
        Mention::Absent
    );

    let bounds = OperatorCall::SpanBounds(SpanBoundsArguments {
        from: 0.into(),
        span: ColumnName::from(String::from("place")),
        start_output: ColumnName::from(String::from("start")),
        end_output: ColumnName::from(String::from("end")),
    });
    assert_eq!(
        service.mentions_column(&bounds, ColumnTarget("start")),
        Mention::Found
    );
    assert_eq!(
        service.mentions_column(&bounds, ColumnTarget("id")),
        Mention::Absent
    );

    let mut steps = filtered_join();
    let selects: Vec<_> = steps[..]
        .iter()
        .enumerate()
        .filter(|(_, call)| matches!(call, OperatorCall::Select(_)))
        .map(|(index, _)| StepNumber::from(index))
        .collect();
    let [left, right, join, _filter] = selects.as_slice() else {
        panic!("expected two inputs, a join and a filter")
    };
    assert_eq!(
        service.step_inputs(&steps, *join),
        StepInputs(vec![*left, *right])
    );
    assert_eq!(service.mark_pushdowns(&mut steps), MarkCount(1));
}

/// Two independently selected inputs feed a join with a single filtered reader.
fn filtered_join() -> Steps {
    let query = r#"let a = select id, file, span from "syntax-tree";
let b = select id, file, kind from "syntax-tree";
let j = select a.id as id, a.file as file, a.span as span, b.kind as kind from a as a join b as b on a.file = b.file;
let f = select id, file, span from j where kind = "call";
emit f subject file key(span);"#;
    let pack = lower_fixture::single_pack("filter", query);
    let ops = setup::operators(Off);
    setup::expansion(setup::relations(Off), ops, Off)
        .expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        })
        .steps
}
