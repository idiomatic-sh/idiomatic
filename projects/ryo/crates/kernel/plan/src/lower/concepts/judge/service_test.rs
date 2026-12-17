//! Unit tests for standalone checked-query judgment and plan identifier conversions.
use super::interface::JudgeServicePort;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use ryo_operators::compare::types::{PlanNumber, WholeNumber};

use crate::cases;
use crate::cases_test::lower_fixture;
use crate::lower::constants::PlanPoint;
use crate::lower::errors::WrittenText;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::schema::RuleId;
use instrumentation::{Off, PointName};
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::ParameterName;
use ryo_ryoql::check::types::NamedRelationSchema;
use ryo_ryoql::check::types::PlanParameter;
use ryo_ryoql::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ShapeColumn;

#[test]
fn judge_query_accepts_valid_query_and_validates_rule_ids() {
    let log = TestEventLog::default();
    check(&super::factory::new(log.clone()), &log);
}
fn check(owner: &impl JudgeServicePort, log: &TestEventLog) {
    let checked = cases::check_query(ALPHA_ROOT_QUERY);

    let point = "ryo_plan::lower::concepts::judge::service::build_judge_pack";
    assert_eq!(count_enters(&log.events(), point), 0);
    let judge_pack = owner.build_judge_pack(&checked);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(judge_pack.pack.rules.len(), 1);
    let judged = lower_fixture::lower_service()
        .judge(&checked, &cases::sample_kinds())
        .expect("valid query judged");
    assert_eq!(judged.headings.len(), 3);
    assert!(u64::from(judged.steps) >= 2);

    let _blank = RuleId::try_from(WrittenText::from(String::from("   "))).expect_err("blank id");
    let valid = RuleId::try_from(WrittenText::from(String::from("R001"))).expect("valid id");
    assert_eq!(valid.to_string(), "R001");
    assert_eq!(
        <&str>::from(PointName::from(PlanPoint::Judge)),
        "plan.judge"
    );
}

#[test]
fn build_judge_pack_keeps_source_and_declared_columns_and_binds_the_flag() {
    let mut checked = cases::check_query(ALPHA_ROOT_QUERY);
    let flag = ParameterName::from(String::from("enabled"));
    checked.parameters.push(PlanParameter {
        name: flag.clone(),
        kind: ParameterType::Flag,
    });
    let number = ParameterName::from(String::from("count"));
    checked.parameters.push(PlanParameter {
        name: number.clone(),
        kind: ParameterType::Number,
    });
    checked.named.push(NamedRelationSchema {
        name: String::from("declared").into(),
        columns: vec![ShapeColumn {
            name: String::from("file").into(),
            kind: CellKind::File,
        }],
    });
    let built = super::factory::new(Off).build_judge_pack(&checked);
    let [rule] = built.pack.rules.as_slice() else {
        panic!("expected one rule")
    };
    assert_eq!(rule.rule.to_string(), "query");
    assert_eq!(rule.source, checked.source);
    assert_eq!(
        rule.context.parameters[&rule.rule][&flag],
        PlanConstant::Text(String::from("true").into())
    );
    assert_eq!(
        rule.context.parameters[&rule.rule][&number],
        PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(0_i64)))
    );
    let [declared] = built.declared.as_slice() else {
        panic!("expected one declaration")
    };
    assert_eq!(declared.name, checked.named[0].name);
    assert_eq!(declared.shape.as_ref(), checked.named[0].columns);
}
