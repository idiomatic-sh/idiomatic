//! Unit tests for standalone checked-query judgment and plan identifier conversions.

use crate::cases::{ALPHA_ROOT_QUERY, check_query, sample_kinds};
use crate::lower::concepts::judge::service::judge_query;
use crate::lower::concepts::judge::types::JudgeDeps;
use crate::lower::constants::PlanPoint;
use crate::lower::types::{RuleId, WrittenText};
use crate::passes::service::PassesService;
use instrumentation::{Off, PointName};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_relations::{CatalogService, DescriptionService, TermsService};

#[test]
fn judge_query_accepts_valid_query_and_validates_rule_ids() {
    let compare = CompareService::new(Off);
    let operators = OperatorCatalogService::new(Off);
    let passes = PassesService::new(Off);
    let deps = JudgeDeps {
        compare: &compare,
        catalog: &CatalogService,
        description: &DescriptionService,
        terms: &TermsService,
        operators: &operators,
        passes: &passes,
        instruments: &Off,
    };
    let checked = check_query(ALPHA_ROOT_QUERY);
    let judged = judge_query(&deps, &checked, &sample_kinds()).expect("valid query judged");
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
