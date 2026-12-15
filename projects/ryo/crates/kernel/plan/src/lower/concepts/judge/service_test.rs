//! Unit tests for standalone checked-query judgment and plan identifier conversions.

use crate::cases::{
    ALPHA_ROOT_QUERY, TestEventLog, check_query, count_enters, count_leaves, sample_kinds,
};
use crate::lower::concepts::judge::service::QueryPacks;
use crate::lower::constants::PlanPoint;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::service_test::lower_fixture::lower_service;
use crate::lower::types::{RuleId, WrittenText};
use instrumentation::PointName;

#[test]
fn judge_query_accepts_valid_query_and_validates_rule_ids() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let log = TestEventLog::default();
    let owner = QueryPacks::new(log.clone());
    let point = "ryo_plan::lower::concepts::judge::service::build_judge_pack";
    assert_eq!(count_enters(&log.events(), point), 0);
    let judge_pack = owner.build_judge_pack(&checked);
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert_eq!(judge_pack.pack.rules.len(), 1);
    let judged = lower_service()
        .judge(&checked, &sample_kinds())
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
    use ryo_operators::{ParameterName, PlanConstant};
    use ryo_ryoql::{NamedRelationSchema, ParameterType, PlanParameter};
    use ryo_table::table::types::{CellKind, ShapeColumn};

    let mut checked = check_query(ALPHA_ROOT_QUERY);
    let flag = ParameterName::from(String::from("enabled"));
    checked.parameters.push(PlanParameter {
        name: flag.clone(),
        kind: ParameterType::Flag,
    });
    checked.named.push(NamedRelationSchema {
        name: String::from("declared").into(),
        columns: vec![ShapeColumn {
            name: String::from("file").into(),
            kind: CellKind::File,
        }],
    });
    let built = QueryPacks::new(instrumentation::Off).build_judge_pack(&checked);
    let [rule] = built.pack.rules.as_slice() else {
        panic!("expected one rule")
    };
    assert_eq!(rule.rule.to_string(), "query");
    assert_eq!(rule.source, checked.source);
    assert_eq!(
        rule.context.parameters[&rule.rule][&flag],
        PlanConstant::Text(String::from("true").into())
    );
    let [declared] = built.declared.as_slice() else {
        panic!("expected one declaration")
    };
    assert_eq!(declared.name, checked.named[0].name);
    assert_eq!(declared.shape.as_ref(), checked.named[0].columns);
}
