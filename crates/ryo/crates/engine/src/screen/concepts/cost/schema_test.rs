//! Tests for family classification and recursive cost scheduling.

use super::schema::{domain_family, need_family};
use super::types::WitnessFamily;
use crate::screen::concepts::compile::types::{DomainId, ScreenDomain, ScreenNeed};
use ryo_tree::KindBits;

#[test]
fn domain_and_need_families_classify_shape_and_logic() {
    let kind_dom = ScreenDomain::Kind(KindBits::from(1_u16));
    assert_eq!(
        domain_family(&kind_dom, &[]),
        WitnessFamily::Shape,
        "Kind domain must belong to WitnessFamily::Shape"
    );
    assert_eq!(
        need_family(&ScreenNeed::Some(DomainId(0_usize)), &[kind_dom], &[]),
        WitnessFamily::Shape,
        "Some(Kind) need must inherit WitnessFamily::Shape"
    );
    assert_eq!(
        need_family(&ScreenNeed::Any, &[], &[]),
        WitnessFamily::Logic,
        "Any need must belong to WitnessFamily::Logic"
    );
}
