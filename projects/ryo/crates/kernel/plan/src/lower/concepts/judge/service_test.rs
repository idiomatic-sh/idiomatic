//! Unit tests for standalone checked-query judgment and plan identifier conversions.

use crate::cases::{ALPHA_ROOT_QUERY, check_query, lower_service, sample_kinds};
use crate::lower::concepts::judge::service::build_judge_pack;
use crate::lower::constants::PlanPoint;
use crate::lower::interface::Lower as _;
use crate::lower::types::{RuleId, WrittenText};
use instrumentation::PointName;

#[test]
fn judge_query_accepts_valid_query_and_validates_rule_ids() {
    let checked = check_query(ALPHA_ROOT_QUERY);
    let judge_pack = build_judge_pack(&checked);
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
